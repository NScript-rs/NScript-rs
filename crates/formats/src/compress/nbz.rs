// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (DirectReader.cpp), Copyright (c) 2001-2018 Ogapee. All rights reserved.

//! NBZ: the original length as a big-endian u32, then a bzip2 stream.

use std::io::{self, Read};

use bzip2::bufread::BzDecoder;

use crate::error::{Error, Result};

const MAX_OUTPUT: u32 = 512 << 20;

/// Whether data is certainly NBZ: a length, a bzip2 header and the start of its first block.
pub(crate) fn is_nbz(data: &[u8]) -> bool {
    matches!(
        data,
        [
            _,
            _,
            _,
            _,
            b'B',
            b'Z',
            b'h',
            b'1'..=b'9',
            b'1',
            b'A',
            b'Y',
            b'&',
            b'S',
            b'Y',
            ..
        ]
    )
}

/// Decompresses an NBZ file. Anything past the declared length is ignored.
pub fn decode_nbz(data: &[u8]) -> Result<Vec<u8>> {
    let Some((length, stream)) = data.split_first_chunk() else {
        return Err(Error::UnexpectedEof);
    };
    let length = u32::from_be_bytes(*length);
    if length > MAX_OUTPUT {
        return Err(Error::TooLarge);
    }
    let length = length as usize;

    // Only a starting guess: the vector grows with what the stream really yields.
    let mut out = Vec::with_capacity(length.min(stream.len().saturating_mul(4)));
    BzDecoder::new(stream)
        .take(length as u64)
        .read_to_end(&mut out)
        .map_err(|e| match e.kind() {
            io::ErrorKind::InvalidInput => Error::Malformed("invalid bzip2 stream"),
            _ => e.into(),
        })?;
    if out.len() < length {
        return Err(Error::UnexpectedEof);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use bzip2::{Compression, write::BzEncoder};

    use super::*;

    fn encode(declared: u32, input: &[u8]) -> Vec<u8> {
        let mut encoder = BzEncoder::new(declared.to_be_bytes().to_vec(), Compression::best());
        encoder.write_all(input).unwrap();
        encoder.finish().unwrap()
    }

    fn sample() -> Vec<u8> {
        (0..5000u32).map(|i| (i * i % 251) as u8).collect()
    }

    #[test]
    fn round_trip() {
        let input = sample();
        assert_eq!(decode_nbz(&encode(5000, &input)).unwrap(), input);
        assert_eq!(decode_nbz(&encode(0, &[])).unwrap(), []);
    }

    #[test]
    fn recognised_by_content() {
        assert!(is_nbz(&encode(5000, &sample())));
        assert!(!is_nbz(&sample()) && !is_nbz(b"\0\0\0\x09BZh9"));
    }

    #[test]
    fn stops_at_declared_length() {
        let input = sample();
        assert_eq!(decode_nbz(&encode(100, &input)).unwrap(), input[..100]);
    }

    #[test]
    fn short_stream() {
        let data = encode(5001, &sample());
        assert!(matches!(decode_nbz(&data), Err(Error::UnexpectedEof)));
    }

    #[test]
    fn every_truncation_fails_or_is_complete() {
        let input = sample();
        let data = encode(5000, &input);
        for end in 0..data.len() {
            // Losing only the end-of-stream trailer still gives the whole output, as in C++.
            match decode_nbz(&data[..end]) {
                Ok(out) => assert_eq!(out, input, "prefix {end}"),
                Err(e) => assert!(matches!(e, Error::UnexpectedEof), "prefix {end}: {e}"),
            }
        }
        assert!(decode_nbz(&data[..data.len() / 2]).is_err());
    }

    #[test]
    fn corrupt_stream() {
        let data = [0, 0, 0, 9, b'n', b'o', b't', b' ', b'b', b'z', b'2'];
        assert!(matches!(decode_nbz(&data), Err(Error::Malformed(_))));
    }

    #[test]
    fn oversized_length() {
        for length in [MAX_OUTPUT + 1, u32::MAX] {
            let data = encode(length, b"x");
            assert!(matches!(decode_nbz(&data), Err(Error::TooLarge)));
        }
        let data = encode(MAX_OUTPUT, b"x");
        assert!(matches!(decode_nbz(&data), Err(Error::UnexpectedEof)));
    }
}
