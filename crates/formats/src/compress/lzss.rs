// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (DirectReader.cpp), Copyright (c) 2001-2018 Ogapee. All rights reserved.

//! LZSS with a 256-byte window, 8-bit match positions and 4-bit match lengths.

use super::bits::BitReader;
use crate::error::{Error, Result};

const MAX_OUTPUT: usize = 512 << 20;
const WINDOW: usize = 256;
const MAX_MATCH: usize = 17;
/// What the window holds at the start, as in Okumura's LZSS. ONScripter has zeros here, which
/// damages files in Narcissu 2 and Higurashi: matches there reach back before the first byte.
const FILL: u8 = b' ';

/// Decompresses exactly `original_len` bytes. A final match that runs past
/// that length is truncated.
pub fn decode_lzss(data: &[u8], original_len: usize) -> Result<Vec<u8>> {
    if original_len > MAX_OUTPUT {
        return Err(Error::TooLarge);
    }
    // A match is the densest token: 13 bits for at most 17 bytes, under 11 per input byte.
    let mut out = Vec::with_capacity(original_len.min(data.len().saturating_mul(11)));
    let mut bits = BitReader::new(data);
    let mut window = [FILL; WINDOW];
    let mut write = WINDOW - MAX_MATCH;

    while out.len() < original_len {
        let literal = bits.read(1)? != 0;
        let (from, len) = if literal {
            (None, 1)
        } else {
            let from = usize::from(bits.read(8)?);
            (Some(from), usize::from(bits.read(4)?) + 2)
        };
        for k in 0..len.min(original_len - out.len()) {
            let byte = match from {
                Some(from) => window[(from + k) % WINDOW],
                None => bits.read(8)?,
            };
            out.push(byte);
            window[write] = byte;
            write = (write + 1) % WINDOW;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compress::bits::BitWriter;

    #[derive(Clone, Copy)]
    enum Token {
        Literal(u8),
        Match { from: u8, len: u32 },
    }
    use Token::{Literal, Match};

    fn encode_tokens(tokens: &[Token]) -> Vec<u8> {
        let mut w = BitWriter::default();
        for &token in tokens {
            match token {
                Literal(b) => {
                    w.put(1, 1);
                    w.put(b.into(), 8);
                }
                Match { from, len } => {
                    w.put(0, 1);
                    w.put(from.into(), 8);
                    w.put(len - 2, 4);
                }
            }
        }
        w.bytes
    }

    /// Greedy encoder that searches every window position, overlapping ones included.
    fn encode(input: &[u8]) -> Vec<u8> {
        let mut window = [FILL; WINDOW];
        let mut write = WINDOW - MAX_MATCH;
        let mut tokens = Vec::new();
        let mut pos = 0;
        while pos < input.len() {
            let mut best = (0, 0);
            for from in 0..WINDOW {
                let mut copy = window;
                let mut len = 0;
                while len < MAX_MATCH && pos + len < input.len() {
                    let byte = copy[(from + len) % WINDOW];
                    if byte != input[pos + len] {
                        break;
                    }
                    copy[(write + len) % WINDOW] = byte;
                    len += 1;
                }
                if len > best.1 {
                    best = (from, len);
                }
            }
            let len = if best.1 >= 2 {
                tokens.push(Match {
                    from: best.0 as u8,
                    len: best.1 as u32,
                });
                best.1
            } else {
                tokens.push(Literal(input[pos]));
                1
            };
            for &byte in &input[pos..pos + len] {
                window[write] = byte;
                write = (write + 1) % WINDOW;
            }
            pos += len;
        }
        encode_tokens(&tokens)
    }

    fn sample() -> Vec<u8> {
        let mut v = b"abcabcabcabc\0\0\0\0\0zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz".to_vec();
        v.extend((0..600u32).map(|i| (i * i % 7) as u8));
        v.extend((0..=255u8).chain(0..=255));
        v
    }

    #[test]
    fn hand_computed() {
        // literal 'a', literal 'b', match(239, 4)
        let data = [0xB0, 0xD8, 0x9D, 0xE4];
        assert_eq!(decode_lzss(&data, 6).unwrap(), b"ababab");
    }

    #[test]
    fn overlapping_match() {
        let data = encode_tokens(&[Literal(b'x'), Match { from: 239, len: 17 }]);
        assert_eq!(decode_lzss(&data, 18).unwrap(), [b'x'; 18]);
    }

    #[test]
    fn window_starts_with_spaces() {
        let data = encode_tokens(&[Match { from: 0, len: 3 }, Match { from: 254, len: 4 }]);
        assert_eq!(decode_lzss(&data, 7).unwrap(), [b' '; 7]);
    }

    #[test]
    fn final_match_is_truncated() {
        let data = encode_tokens(&[Literal(7), Match { from: 239, len: 10 }]);
        assert_eq!(decode_lzss(&data, 4).unwrap(), [7; 4]);
    }

    #[test]
    fn round_trip() {
        let input = sample();
        let data = encode(&input);
        assert!(data.len() < input.len());
        assert_eq!(decode_lzss(&data, input.len()).unwrap(), input);
    }

    #[test]
    fn every_truncation_fails() {
        let input = sample();
        let data = encode(&input);
        for end in 0..data.len() {
            let result = decode_lzss(&data[..end], input.len());
            assert!(matches!(result, Err(Error::UnexpectedEof)), "prefix {end}");
        }
    }

    #[test]
    fn declared_sizes() {
        assert_eq!(decode_lzss(&[], 0).unwrap(), []);
        assert!(matches!(
            decode_lzss(&[0xff], MAX_OUTPUT),
            Err(Error::UnexpectedEof)
        ));
        for len in [MAX_OUTPUT + 1, usize::MAX] {
            assert!(matches!(decode_lzss(&[0xff], len), Err(Error::TooLarge)));
        }
    }
}
