// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (SarReader.cpp), Copyright (c) 2001-2014 Ogapee. All rights reserved.

//! SAR, NSA and NS2 archives.

mod set;

pub use set::{ArchiveSet, ArchiveSetOptions, Ns2Order};

use crate::{Error, KeyTable, Result, compress};
use std::collections::HashMap;
use std::io::{BufReader, Read, Seek, SeekFrom};

/// ONScripter keeps names in a 256-byte buffer.
const MAX_NAME: usize = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Sar,
    Nsa,
    Ns2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    None,
    Spb,
    Lzss,
    Nbz,
}

impl Compression {
    fn from_nsa(value: u8) -> Result<Self> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Spb),
            2 => Ok(Self::Lzss),
            4 => Ok(Self::Nbz),
            other => Err(Error::UnknownCompression(other)),
        }
    }

    /// `.spb` and `.nbz` files are compressed even if nothing else says so.
    pub fn from_name(name: &[u8]) -> Self {
        let extension = name.rsplit(|&b| b == b'.').next().unwrap_or_default();
        if extension.len() == name.len() {
            Self::None
        } else if extension.eq_ignore_ascii_case(b"spb") {
            Self::Spb
        } else if extension.eq_ignore_ascii_case(b"nbz") {
            Self::Nbz
        } else {
            Self::None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The name in the game's own encoding, normalised by [`normalize_name`].
    pub name: Vec<u8>,
    pub compression: Compression,
    /// Position from the start of the archive file.
    pub offset: u64,
    /// Length inside the archive.
    pub stored_len: u32,
    /// Length after decompression as declared by the header. Only LZSS relies on it.
    pub declared_len: u32,
}

/// Upper-cases ASCII letters and turns `/` into `\`, as ONScripter does before comparing.
///
/// This works on single bytes, so the second byte of a Shift-JIS character can be folded
/// too. Both sides of every comparison get the same treatment.
pub fn normalize_name(name: &[u8]) -> Vec<u8> {
    name.iter()
        .map(|b| match b {
            b'/' => b'\\',
            b => b.to_ascii_uppercase(),
        })
        .collect()
}

/// An open archive. Only the header is held in memory.
#[derive(Debug)]
pub struct Archive<R> {
    reader: R,
    entries: Vec<Entry>,
    index: HashMap<Vec<u8>, usize>,
    key_table: Option<KeyTable>,
}

impl<R: Read + Seek> Archive<R> {
    /// Reads the header. `skip` is the number of junk bytes before it: 0 normally, 1 or 2
    /// for games that use the `ns2` or `ns3` script commands.
    pub fn open(
        mut reader: R,
        kind: ArchiveKind,
        skip: u32,
        key_table: Option<KeyTable>,
    ) -> Result<Self> {
        reader.seek(SeekFrom::Start(skip.into()))?;
        let mut header = Header {
            reader: BufReader::new(&mut reader),
            position: skip.into(),
            key_table: key_table.as_ref(),
        };
        let entries = match kind {
            ArchiveKind::Ns2 => read_ns2(&mut header, skip)?,
            _ => read_sar_or_nsa(&mut header, kind, skip)?,
        };
        let mut index = HashMap::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            // The first of several equal names wins.
            index.entry(entry.name.clone()).or_insert(i);
        }
        Ok(Self {
            reader,
            entries,
            index,
            key_table,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn find(&self, name: &[u8]) -> Option<usize> {
        self.index.get(&normalize_name(name)).copied()
    }

    /// Reads and decompresses a file.
    pub fn read(&mut self, index: usize) -> Result<Vec<u8>> {
        let data = self.read_stored(index)?;
        let entry = &self.entries[index];
        decompress(data, entry.compression, entry.declared_len)
    }

    /// Reads a file as stored, with only the key table applied.
    pub fn read_stored(&mut self, index: usize) -> Result<Vec<u8>> {
        let entry = &self.entries[index];
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        let mut data = Vec::new();
        // `take` keeps a false length from causing a huge allocation.
        (&mut self.reader)
            .take(entry.stored_len.into())
            .read_to_end(&mut data)?;
        if data.len() != entry.stored_len as usize {
            return Err(Error::UnexpectedEof);
        }
        if let Some(table) = &self.key_table {
            table.decode_in_place(&mut data);
        }
        Ok(data)
    }
}

pub(crate) fn decompress(
    data: Vec<u8>,
    compression: Compression,
    declared_len: u32,
) -> Result<Vec<u8>> {
    let data = match compression {
        Compression::None => data,
        Compression::Spb => return compress::decode_spb(&data),
        Compression::Lzss => compress::decode_lzss(&data, declared_len as usize)?,
        Compression::Nbz => return compress::decode_nbz(&data),
    };
    // Narcissu 2 has NBZ data under names such as `x.bmp`, some of it inside LZSS.
    if compress::is_nbz(&data) {
        return compress::decode_nbz(&data);
    }
    Ok(data)
}

/// Reads header fields, applying the key table and counting bytes.
struct Header<'a, R> {
    reader: BufReader<R>,
    position: u64,
    key_table: Option<&'a KeyTable>,
}

impl<R: Read> Header<'_, R> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        self.reader.read_exact(&mut bytes)?;
        self.position += N as u64;
        if let Some(table) = self.key_table {
            table.decode_in_place(&mut bytes);
        }
        Ok(bytes)
    }

    fn u8(&mut self) -> Result<u8> {
        self.bytes().map(|[b]| b)
    }

    fn u32_be(&mut self) -> Result<u32> {
        self.bytes().map(u32::from_be_bytes)
    }

    fn u32_le(&mut self) -> Result<u32> {
        self.bytes().map(u32::from_le_bytes)
    }

    fn name(&mut self, end: u8) -> Result<Vec<u8>> {
        let mut name = Vec::new();
        loop {
            let b = self.u8()?;
            if b == end {
                return Ok(normalize_name(&name));
            }
            if name.len() == MAX_NAME {
                return Err(Error::Malformed("archive file name is too long"));
            }
            name.push(b);
        }
    }
}

fn read_sar_or_nsa<R: Read>(
    header: &mut Header<'_, R>,
    kind: ArchiveKind,
    skip: u32,
) -> Result<Vec<Entry>> {
    let count = u16::from_be_bytes(header.bytes()?);
    let base = u64::from(header.u32_be()?) + u64::from(skip);
    let mut entries = Vec::new();
    for _ in 0..count {
        let name = header.name(0)?;
        let mut compression = match kind {
            ArchiveKind::Nsa => Compression::from_nsa(header.u8()?)?,
            _ => Compression::None,
        };
        if compression == Compression::None {
            compression = Compression::from_name(&name);
        }
        let offset = base + u64::from(header.u32_be()?);
        let stored_len = header.u32_be()?;
        let declared_len = match kind {
            ArchiveKind::Nsa => header.u32_be()?,
            _ => stored_len,
        };
        entries.push(Entry {
            name,
            compression,
            offset,
            stored_len,
            declared_len,
        });
    }
    Ok(entries)
}

/// NS2 gives no count. The list ends at the first byte that is not a quote, or at the
/// data offset. Files follow one another in header order.
fn read_ns2<R: Read>(header: &mut Header<'_, R>, skip: u32) -> Result<Vec<Entry>> {
    let mut offset = u64::from(header.u32_le()?) + u64::from(skip);
    let data_start = offset;
    let mut entries = Vec::new();
    while header.position < data_start && header.u8()? == b'"' {
        let name = header.name(b'"')?;
        let stored_len = header.u32_le()?;
        entries.push(Entry {
            compression: Compression::from_name(&name),
            name,
            offset,
            stored_len,
            declared_len: stored_len,
        });
        offset += u64::from(stored_len);
    }
    if header.position > data_start {
        return Err(Error::Malformed("NS2 header runs past its data offset"));
    }
    Ok(entries)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::key_table::tests::{encode, fake_exe};
    use std::io::{Cursor, Write};

    /// Name, compression byte, stored data, original length.
    pub(crate) type File<'a> = (&'a [u8], u8, &'a [u8], u32);

    pub(crate) fn build(kind: ArchiveKind, files: &[File]) -> Vec<u8> {
        let mut table = Vec::new();
        let mut data = Vec::<u8>::new();
        for (name, compression, stored, original) in files {
            let len = stored.len() as u32;
            if kind == ArchiveKind::Ns2 {
                table.push(b'"');
                table.extend(*name);
                table.push(b'"');
                table.extend(len.to_le_bytes());
            } else {
                table.extend(*name);
                table.push(0);
                if kind == ArchiveKind::Nsa {
                    table.push(*compression);
                }
                table.extend((data.len() as u32).to_be_bytes());
                table.extend(len.to_be_bytes());
                if kind == ArchiveKind::Nsa {
                    table.extend(original.to_be_bytes());
                }
            }
            data.extend(*stored);
        }
        let mut out = Vec::new();
        if kind == ArchiveKind::Ns2 {
            table.push(b'e');
            out.extend((table.len() as u32 + 4).to_le_bytes());
        } else {
            out.extend((files.len() as u16).to_be_bytes());
            out.extend((table.len() as u32 + 6).to_be_bytes());
        }
        out.extend(table);
        out.extend(data);
        out
    }

    fn open(bytes: &[u8], kind: ArchiveKind) -> Result<Archive<Cursor<&[u8]>>> {
        Archive::open(Cursor::new(bytes), kind, 0, None)
    }

    const FILES: &[File] = &[
        (b"bmp\\Title.bmp", 0, b"picture", 7),
        (b"empty", 0, b"", 0),
        (b"BMP\\TITLE.BMP", 0, b"shadowed", 8),
        (b"wave/a.ogg", 0, b"sound", 5),
    ];

    #[test]
    fn all_kinds_round_trip() {
        for kind in [ArchiveKind::Sar, ArchiveKind::Nsa, ArchiveKind::Ns2] {
            let bytes = build(kind, FILES);
            let mut archive = open(&bytes, kind).unwrap();
            assert_eq!(archive.entries().len(), 4);
            let title = archive.find(b"BMP/title.BMP").unwrap();
            assert_eq!(archive.read(title).unwrap(), b"picture", "{kind:?}");
            let sound = archive.find(b"wave\\A.ogg").unwrap();
            assert_eq!(archive.read(sound).unwrap(), b"sound", "{kind:?}");
            let empty = archive.find(b"EMPTY").unwrap();
            assert_eq!(archive.read(empty).unwrap(), b"");
            assert_eq!(archive.find(b"missing"), None);
        }
    }

    #[test]
    fn nsa_header_bytes() {
        // Written out by hand from the format description.
        let bytes = b"\x00\x01\x00\x00\x00\x15a\x00\x00\
            \x00\x00\x00\x01\x00\x00\x00\x02\x00\x00\x00\x02\x99ok";
        assert_eq!(bytes.len(), 24);
        let mut archive = open(bytes, ArchiveKind::Nsa).unwrap();
        assert_eq!(archive.entries()[0].offset, 0x16);
        assert_eq!(archive.read(0).unwrap(), b"ok");
    }

    #[test]
    fn skip_and_key_table() {
        let table = KeyTable::from_exe(&fake_exe()).unwrap();
        for kind in [ArchiveKind::Nsa, ArchiveKind::Ns2] {
            let mut bytes = vec![0xaa, 0xbb];
            bytes.extend(build(kind, FILES).into_iter().map(encode));
            let mut archive =
                Archive::open(Cursor::new(&bytes), kind, 2, Some(table.clone())).unwrap();
            assert_eq!(archive.read(0).unwrap(), b"picture");
            assert_eq!(archive.read(3).unwrap(), b"sound");
        }
    }

    #[test]
    fn compression_by_number_and_by_name() {
        let mut nbz = 5u32.to_be_bytes().to_vec();
        let mut encoder = bzip2::write::BzEncoder::new(&mut nbz, bzip2::Compression::best());
        encoder.write_all(b"hello").unwrap();
        encoder.finish().unwrap();
        // LZSS literals 'h' and 'i': 1 01101000 1 01101001.
        let lzss = [0b1011_0100, 0b0101_1010, 0b0100_0000];
        let bytes = build(
            ArchiveKind::Nsa,
            &[
                (b"a.wav", 4, &nbz, 5),
                (b"b.nbz", 0, &nbz, 0),
                (b"c.bmp", 2, &lzss, 2),
            ],
        );
        let mut archive = open(&bytes, ArchiveKind::Nsa).unwrap();
        assert_eq!(archive.read(0).unwrap(), b"hello");
        assert_eq!(archive.read(1).unwrap(), b"hello");
        assert_eq!(archive.read(2).unwrap(), b"hi");
        assert_eq!(archive.read_stored(2).unwrap(), lzss);
        assert_eq!(Compression::from_name(b"spb"), Compression::None);
    }

    #[test]
    fn bad_input_is_an_error() {
        for kind in [ArchiveKind::Sar, ArchiveKind::Nsa, ArchiveKind::Ns2] {
            let bytes = build(kind, FILES);
            let data_start = open(&bytes, kind).unwrap().entries()[0].offset as usize;
            for end in 0..data_start - 1 {
                assert!(open(&bytes[..end], kind).is_err(), "{kind:?} {end}");
            }
            let mut cut = open(&bytes[..bytes.len() - 1], kind).unwrap();
            assert!(matches!(cut.read(3), Err(Error::UnexpectedEof)));
        }
        let unknown = build(ArchiveKind::Nsa, &[(b"x", 9, b"", 0)]);
        assert!(matches!(
            open(&unknown, ArchiveKind::Nsa),
            Err(Error::UnknownCompression(9))
        ));
        let long = build(ArchiveKind::Sar, &[(&[b'n'; 256], 0, b"", 0)]);
        assert!(open(&long, ArchiveKind::Sar).is_err());
    }

    #[test]
    fn ns2_without_end_marker() {
        // The data itself starts with a quote, so only the data offset ends the list.
        let bytes = b"\x0b\0\0\0\"a\"\x02\0\0\0\"!";
        let mut archive = open(bytes, ArchiveKind::Ns2).unwrap();
        assert_eq!(archive.entries().len(), 1);
        assert_eq!(archive.read(0).unwrap(), b"\"!");
    }
}
