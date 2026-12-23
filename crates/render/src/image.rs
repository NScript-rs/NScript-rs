// SPDX-License-Identifier: GPL-2.0-or-later

use std::fmt;
use std::io::Cursor;

use ::image::{ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};

use crate::Surface;
use crate::surface::{rgb, size_fits};

#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub surface: Surface,
    /// Whether the file carries its own transparency. True for every PNG, as in ONScripter, and for 32-bit BMP files whose header declares an alpha mask.
    pub has_alpha: bool,
    /// Palette of a BMP with 8 or fewer bits per pixel, as opaque pixels. Empty otherwise.
    pub palette: Vec<u32>,
}

#[derive(Debug)]
pub struct ImageError(String);

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ImageError {}

fn fail(message: impl Into<String>) -> ImageError {
    ImageError(message.into())
}

fn decode_error(error: ::image::ImageError) -> ImageError {
    fail(format!("cannot decode image: {error}"))
}

/// Decodes a BMP, PNG, JPEG or GIF (first frame), detected from the content. Pixels are `0xAARRGGBB`.
pub fn decode_image(data: &[u8]) -> Result<DecodedImage, ImageError> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|error| fail(format!("cannot read image: {error}")))?;
    let format = reader
        .format()
        .ok_or_else(|| fail("unknown image format"))?;
    if !matches!(
        format,
        ImageFormat::Bmp | ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif
    ) {
        return Err(fail("unsupported image format"));
    }

    let mut limits = Limits::default();
    limits.max_alloc = Some(1 << 30);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(decode_error)?;

    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || !size_fits(width, height) {
        return Err(fail(format!(
            "image size {width}x{height} is not supported"
        )));
    }
    limits
        .reserve(decoder.total_bytes())
        .map_err(decode_error)?;
    decoder.set_limits(limits).map_err(decode_error)?;
    let color = decoder.color_type();
    let mut pixels = read_pixels(decoder, width as usize * height as usize)?;

    let (bmp_alpha, palette) = match format {
        ImageFormat::Bmp => bmp_info(data),
        _ => (false, Vec::new()),
    };
    let has_alpha = match format {
        ImageFormat::Bmp => bmp_alpha,
        ImageFormat::Png => true,
        ImageFormat::Gif => pixels.iter().any(|p| p >> 24 != 0xff),
        _ => false,
    };
    if !has_alpha && color.has_alpha() {
        pixels.iter_mut().for_each(|p| *p |= 0xff00_0000);
    }
    let surface = Surface::from_pixels(width, height, pixels)
        .ok_or_else(|| fail("decoded pixels do not match the image size"))?;
    Ok(DecodedImage {
        surface,
        has_alpha,
        palette,
    })
}

/// Decodes to `0xAARRGGBB`. The usual formats are decoded in place, because long animations
/// take hundreds of megabytes.
fn read_pixels(decoder: impl ImageDecoder, count: usize) -> Result<Vec<u32>, ImageError> {
    let mut pixels = vec![0u32; count];
    let bytes: &mut [u8] = bytemuck::cast_slice_mut(&mut pixels);
    match decoder.color_type() {
        ColorType::Rgba8 => {
            decoder.read_image(bytes).map_err(decode_error)?;
            for pixel in &mut pixels {
                let [r, g, b, a] = pixel.to_ne_bytes();
                *pixel = u32::from_be_bytes([a, r, g, b]);
            }
        }
        ColorType::Rgb8 => {
            decoder
                .read_image(&mut bytes[..count * 3])
                .map_err(decode_error)?;
            // From the end, so that nothing is overwritten before it is read.
            for i in (0..count).rev() {
                let [r, g, b] = [bytes[i * 3], bytes[i * 3 + 1], bytes[i * 3 + 2]];
                bytes[i * 4..][..4].copy_from_slice(&rgb(r, g, b).to_ne_bytes());
            }
        }
        _ => {
            let image = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
            for (pixel, rgba) in pixels.iter_mut().zip(image.into_rgba8().pixels()) {
                let [r, g, b, a] = rgba.0;
                *pixel = u32::from_be_bytes([a, r, g, b]);
            }
        }
    }
    Ok(pixels)
}

/// The alpha flag and palette, read from the BMP header because the decoder does not report them.
fn bmp_info(data: &[u8]) -> (bool, Vec<u32>) {
    let Some(header_size) = le_u32(data, 14) else {
        return (false, Vec::new());
    };
    let core = header_size == 12;
    if !core && header_size < 40 {
        return (false, Vec::new());
    }
    let (bits_at, entry_len) = if core { (24, 3) } else { (28, 4) };
    let Some(bits) = le_u16(data, bits_at) else {
        return (false, Vec::new());
    };
    let compression = if core { None } else { le_u32(data, 30) };
    let colours_used = if core {
        0
    } else {
        le_u32(data, 46).unwrap_or(0)
    };
    let alpha = header_size >= 56
        && bits == 32
        && compression == Some(3)
        && le_u32(data, 66).is_some_and(|mask| mask != 0);
    let palette = if (1..=8).contains(&bits) {
        bmp_palette(data, header_size, entry_len, bits, colours_used)
    } else {
        Vec::new()
    };
    (alpha, palette)
}

/// Opaque entries that follow the header. Only complete entries are returned.
fn bmp_palette(
    data: &[u8],
    header_size: u32,
    entry_len: usize,
    bits: u16,
    colours_used: u32,
) -> Vec<u32> {
    let max = 1usize << bits;
    let count = match colours_used {
        0 => max,
        n => usize::try_from(n).map_or(max, |n| n.min(max)),
    };
    let entries = usize::try_from(header_size)
        .ok()
        .and_then(|size| size.checked_add(14))
        .and_then(|start| data.get(start..))
        .unwrap_or(&[]);
    entries
        .chunks_exact(entry_len)
        .take(count)
        .filter_map(|entry| match entry {
            [b, g, r, ..] => Some(rgb(*r, *g, *b)),
            _ => None,
        })
        .collect()
}

fn le_bytes<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..)?.first_chunk::<N>().copied()
}

fn le_u16(data: &[u8], at: usize) -> Option<u16> {
    le_bytes(data, at).map(u16::from_le_bytes)
}

fn le_u32(data: &[u8], at: usize) -> Option<u32> {
    le_bytes(data, at).map(u32::from_le_bytes)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::{Duration, Instant};

    use ::image::codecs::gif::GifEncoder;
    use ::image::codecs::jpeg::JpegEncoder;
    use ::image::codecs::png::PngEncoder;
    use ::image::{ExtendedColorType, Frame, ImageEncoder, ImageFormat, Rgba, RgbaImage};

    use super::*;

    /// A BMP file, built field by field.
    struct Bmp {
        header_size: u32,
        width: i32,
        height: i32,
        bits: u16,
        compression: u32,
        colours_used: u32,
        alpha_mask: bool,
        /// Red, green, blue.
        palette: Vec<[u8; 3]>,
        rows: Vec<u8>,
    }

    impl Bmp {
        fn new(width: i32, height: i32, bits: u16, rows: Vec<u8>) -> Self {
            Self {
                header_size: 40,
                width,
                height,
                bits,
                compression: 0,
                colours_used: 0,
                alpha_mask: false,
                palette: Vec::new(),
                rows,
            }
        }

        fn bytes(&self) -> Vec<u8> {
            let core = self.header_size == 12;
            let mut info = vec![0u8; self.header_size as usize];
            info[..4].copy_from_slice(&self.header_size.to_le_bytes());
            if core {
                info[4..6].copy_from_slice(&(self.width as u16).to_le_bytes());
                info[6..8].copy_from_slice(&(self.height as u16).to_le_bytes());
                info[8..10].copy_from_slice(&1u16.to_le_bytes());
                info[10..12].copy_from_slice(&self.bits.to_le_bytes());
            } else {
                info[4..8].copy_from_slice(&self.width.to_le_bytes());
                info[8..12].copy_from_slice(&self.height.to_le_bytes());
                info[12..14].copy_from_slice(&1u16.to_le_bytes());
                info[14..16].copy_from_slice(&self.bits.to_le_bytes());
                info[16..20].copy_from_slice(&self.compression.to_le_bytes());
                info[32..36].copy_from_slice(&self.colours_used.to_le_bytes());
                if self.alpha_mask {
                    let masks = [0xff_0000u32, 0xff00, 0xff, 0xff00_0000];
                    for (i, mask) in masks.iter().enumerate() {
                        info[40 + 4 * i..44 + 4 * i].copy_from_slice(&mask.to_le_bytes());
                    }
                }
            }
            let mut palette = Vec::new();
            for &[r, g, b] in &self.palette {
                palette.extend_from_slice(&[b, g, r]);
                if !core {
                    palette.push(0);
                }
            }
            let offset = 14 + info.len() + palette.len();
            let mut file = b"BM".to_vec();
            file.extend_from_slice(&((offset + self.rows.len()) as u32).to_le_bytes());
            file.extend_from_slice(&[0; 4]);
            file.extend_from_slice(&(offset as u32).to_le_bytes());
            file.extend(info);
            file.extend(palette);
            file.extend(&self.rows);
            file
        }
    }

    /// Rows of pixels, each padded to 4 bytes, stored bottom-up unless `top_down`.
    fn rows(
        width: u32,
        height: u32,
        bytes_per_pixel: usize,
        top_down: bool,
        bytes: impl Fn(u32, u32) -> Vec<u8>,
    ) -> Vec<u8> {
        let stride = (width as usize * bytes_per_pixel + 3) & !3;
        let ys: Vec<u32> = if top_down {
            (0..height).collect()
        } else {
            (0..height).rev().collect()
        };
        let mut out = Vec::new();
        for y in ys {
            let start = out.len();
            for x in 0..width {
                out.extend(bytes(x, y));
            }
            out.resize(start + stride, 0);
        }
        out
    }

    fn colour(x: u32, y: u32) -> [u8; 3] {
        [(x * 80) as u8, (y * 90) as u8, (x * 7 + y * 31) as u8]
    }

    fn bgr(x: u32, y: u32) -> Vec<u8> {
        let [r, g, b] = colour(x, y);
        vec![b, g, r]
    }

    fn assert_colours(
        image: &DecodedImage,
        width: u32,
        height: u32,
        colour: impl Fn(u32, u32) -> [u8; 3],
    ) {
        assert_eq!(
            (image.surface.width(), image.surface.height()),
            (width, height)
        );
        for y in 0..height {
            for x in 0..width {
                let [r, g, b] = colour(x, y);
                assert_eq!(image.surface.pixel(x, y), rgb(r, g, b), "pixel {x},{y}");
            }
        }
    }

    #[test]
    fn bmp_24_bit_odd_width_bottom_up_and_top_down() {
        for top_down in [false, true] {
            let height = if top_down { -2 } else { 2 };
            let data = rows(3, 2, 3, top_down, bgr);
            let bytes = Bmp::new(3, height, 24, data).bytes();
            let image = decode_image(&bytes).unwrap();
            assert_colours(&image, 3, 2, colour);
            assert!(!image.has_alpha);
            assert!(image.palette.is_empty());
        }
    }

    #[test]
    fn bmp_8_bit_palette_is_exact() {
        let palette = vec![[255, 0, 0], [0, 255, 0], [0, 0, 255]];
        let data = rows(5, 2, 1, false, |x, y| vec![((x + y) % 3) as u8]);
        let mut bmp = Bmp::new(5, 2, 8, data);
        bmp.colours_used = 3;
        bmp.palette = palette;
        let image = decode_image(&bmp.bytes()).unwrap();
        assert_eq!(
            image.palette,
            vec![rgb(255, 0, 0), rgb(0, 255, 0), rgb(0, 0, 255)]
        );
        assert!(!image.has_alpha);
        assert_colours(&image, 5, 2, |x, y| match (x + y) % 3 {
            0 => [255, 0, 0],
            1 => [0, 255, 0],
            _ => [0, 0, 255],
        });
    }

    #[test]
    fn bmp_8_bit_zero_colours_used_means_256_entries() {
        let palette: Vec<[u8; 3]> = (0..=255u8).map(|v| [v, v / 2, 255 - v]).collect();
        let data = rows(1, 1, 1, false, |_, _| vec![7]);
        let mut bmp = Bmp::new(1, 1, 8, data);
        bmp.palette = palette.clone();
        let image = decode_image(&bmp.bytes()).unwrap();
        assert_eq!(image.palette.len(), 256);
        assert_eq!(
            image.palette[7],
            rgb(palette[7][0], palette[7][1], palette[7][2])
        );
    }

    #[test]
    fn bmp_palette_keeps_only_complete_entries() {
        let mut bmp = Bmp::new(1, 1, 8, rows(1, 1, 1, false, |_, _| vec![0]));
        bmp.palette = vec![[1, 2, 3]; 256];
        let bytes = bmp.bytes();
        let cut = 14 + 40 + 2 * 4 + 3;
        let (alpha, palette) = bmp_info(&bytes[..cut]);
        assert!(!alpha);
        assert_eq!(palette, vec![rgb(1, 2, 3), rgb(1, 2, 3)]);
    }

    #[test]
    fn bmp_32_bit_without_alpha_is_opaque() {
        let data = rows(3, 2, 4, false, |x, y| {
            vec![colour(x, y)[2], colour(x, y)[1], colour(x, y)[0], 0]
        });
        let image = decode_image(&Bmp::new(3, 2, 32, data).bytes()).unwrap();
        assert!(!image.has_alpha);
        assert!(image.palette.is_empty());
        assert_colours(&image, 3, 2, colour);
    }

    #[test]
    fn bmp_32_bit_with_alpha_mask_keeps_alpha() {
        let alpha = |x: u32, y: u32| (x * 100 + y * 50) as u8;
        let data = rows(2, 2, 4, true, |x, y| {
            let [r, g, b] = colour(x, y);
            vec![b, g, r, alpha(x, y)]
        });
        let mut bmp = Bmp::new(2, -2, 32, data);
        bmp.header_size = 56;
        bmp.compression = 3;
        bmp.alpha_mask = true;
        let image = decode_image(&bmp.bytes()).unwrap();
        assert!(image.has_alpha);
        for y in 0..2 {
            for x in 0..2 {
                let [r, g, b] = colour(x, y);
                let want = u32::from_be_bytes([alpha(x, y), r, g, b]);
                assert_eq!(image.surface.pixel(x, y), want);
            }
        }
    }

    #[test]
    fn png_without_alpha_is_opaque_but_has_alpha_flag() {
        let pixels: Vec<u8> = (0..2)
            .flat_map(|y| (0..3).flat_map(move |x| colour(x, y)))
            .collect();
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(&pixels, 3, 2, ExtendedColorType::Rgb8)
            .unwrap();
        let image = decode_image(&out).unwrap();
        assert!(image.has_alpha);
        assert_colours(&image, 3, 2, colour);
    }

    #[test]
    fn png_with_alpha_keeps_alpha() {
        let alphas = [0u8, 128, 255, 7];
        let pixels: Vec<u8> = alphas
            .iter()
            .enumerate()
            .flat_map(|(i, &a)| [10 * i as u8, 20, 30, a])
            .collect();
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(&pixels, 2, 2, ExtendedColorType::Rgba8)
            .unwrap();
        let image = decode_image(&out).unwrap();
        assert!(image.has_alpha);
        for (i, &a) in alphas.iter().enumerate() {
            let (x, y) = (i as u32 % 2, i as u32 / 2);
            let want = u32::from_be_bytes([a, 10 * i as u8, 20, 30]);
            assert_eq!(image.surface.pixel(x, y), want);
        }
    }

    #[test]
    fn gif_first_frame_is_decoded() {
        let first = RgbaImage::from_fn(3, 2, |x, y| Rgba([colour(x, y)[0], 0, 0, 255]));
        let second = RgbaImage::from_pixel(3, 2, Rgba([0, 0, 0, 255]));
        let mut out = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut out);
            encoder.encode_frame(Frame::new(first)).unwrap();
            encoder.encode_frame(Frame::new(second)).unwrap();
        }
        let image = decode_image(&out).unwrap();
        assert!(!image.has_alpha);
        assert_colours(&image, 3, 2, |x, y| [colour(x, y)[0], 0, 0]);
    }

    #[test]
    fn gif_transparent_pixel_sets_has_alpha() {
        let img = RgbaImage::from_fn(2, 1, |x, _| {
            if x == 0 {
                Rgba([200, 0, 0, 0])
            } else {
                Rgba([0, 0, 200, 255])
            }
        });
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Gif).unwrap();
        let image = decode_image(&out.into_inner()).unwrap();
        assert!(image.has_alpha);
        assert_eq!(image.surface.pixel(0, 0) >> 24, 0);
        assert_eq!(image.surface.pixel(1, 0) >> 24, 0xff);
    }

    #[test]
    fn jpeg_is_close_and_opaque() {
        let pixels: Vec<u8> = (0..16)
            .flat_map(|y| (0..16).flat_map(move |x| colour(x, y)))
            .collect();
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 100)
            .write_image(&pixels, 16, 16, ExtendedColorType::Rgb8)
            .unwrap();
        let image = decode_image(&out).unwrap();
        assert!(!image.has_alpha);
        for y in 0..16 {
            for x in 0..16 {
                let [r, g, b] = colour(x, y);
                let px = image.surface.pixel(x, y);
                assert_eq!(px >> 24, 0xff);
                for (shift, want) in [(16, r), (8, g), (0, b)] {
                    let got = ((px >> shift) & 0xff) as i32;
                    assert!((got - i32::from(want)).abs() <= 8, "pixel {x},{y}");
                }
            }
        }
    }

    #[test]
    fn garbage_and_empty_input_are_errors() {
        assert!(decode_image(b"not an image at all").is_err());
        assert!(decode_image(&[0x89, b'P', b'N', b'G']).is_err());
        assert!(decode_image(&[]).is_err());
    }

    #[test]
    fn every_truncation_is_handled() {
        let bmp = Bmp::new(3, 2, 24, rows(3, 2, 3, false, bgr)).bytes();
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&[1, 2, 3, 4, 5, 6, 7, 8], 2, 1, ExtendedColorType::Rgba8)
            .unwrap();
        assert!(decode_image(&bmp).is_ok());
        assert!(decode_image(&png).is_ok());
        for len in 0..bmp.len() {
            let _ = decode_image(&bmp[..len]);
        }
        for len in 0..png.len() {
            let _ = decode_image(&png[..len]);
        }
    }

    #[test]
    fn oversized_or_empty_dimensions_are_refused_quickly() {
        let start = Instant::now();
        let huge = Bmp::new(60_000, 60_000, 24, Vec::new()).bytes();
        assert!(decode_image(&huge).is_err());
        assert!(decode_image(&Bmp::new(0, 2, 24, Vec::new()).bytes()).is_err());
        assert!(decode_image(&Bmp::new(2, 0, 24, Vec::new()).bytes()).is_err());
        assert!(decode_image(&Bmp::new(16_385, 1, 24, Vec::new()).bytes()).is_err());
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
