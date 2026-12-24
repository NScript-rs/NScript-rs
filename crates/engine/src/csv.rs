// SPDX-License-Identifier: GPL-2.0-or-later

//! `csvopen` and the commands that read or write the open file.
//!
//! The manual says little about the format. As in ONScripter-EN, values are read one after
//! another, whatever line they are on. Quotes are read and written as in spreadsheets. Lines
//! are written with a line break between them and none at the end, because the example that
//! comes with NScripter reads until `csveof` and an empty last line would count as a value.

use nscript_script::{ArgValue, VarRef};
use nscript_vm::Result;

use crate::{Assets, Engine, args::Args};

/// `rc` and `wc` hide the text in this way, like `nscript.dat`. What the original does is not
/// documented, so its files may not be readable here.
const KEY: u8 = 0x84;

/// The open file.
#[derive(Default)]
pub(crate) enum Csv {
    #[default]
    Closed,
    Read {
        /// The next value is at the end.
        values: Vec<Vec<u8>>,
    },
    Write {
        name: Vec<u8>,
        text: Vec<u8>,
        hidden: bool,
    },
}

impl Engine {
    /// Carries out a command about CSV files. Returns whether it is one.
    pub(crate) fn csv_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        match name {
            "csvopen" => {
                self.close_csv();
                self.open_csv(a.bytes(0), a.bytes(1));
            }
            "csvclose" => self.close_csv(),
            "csveof" => {
                let at_end = matches!(&self.csv, Csv::Read { values } if values.is_empty());
                self.store(a.target(0), at_end.into())?;
            }
            "csvread" => {
                for i in 0..a.len() {
                    let value = match &mut self.csv {
                        Csv::Read { values } => values.pop(),
                        _ => return Ok(true),
                    };
                    let value = value.unwrap_or_default();
                    match a.target(i) {
                        target @ Some(VarRef::Str(_)) => self.store_str(target, value)?,
                        target => self.store(target, leading_number(&value))?,
                    }
                }
            }
            "csvwrite" => {
                if let Csv::Write { text, .. } = &mut self.csv {
                    if !text.is_empty() {
                        text.extend(b"\r\n");
                    }
                    write_line(text, a.0);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn open_csv(&mut self, name: &[u8], mode: &[u8]) {
        let hidden = mode.ends_with(b"c");
        self.csv = match mode {
            b"r" | b"rc" => {
                // A file that the game wrote counts before one that came with it.
                let own = self.files.storage.read(name);
                let data = own.or_else(|| Assets::read(&mut self.files, name));
                let mut text = data.unwrap_or_default();
                if hidden {
                    text.iter_mut().for_each(|b| *b ^= KEY);
                }
                let mut values = self.read_values(&text);
                values.reverse();
                Csv::Read { values }
            }
            // No other files, so that a script cannot replace a program or another script.
            b"w" | b"wc" if name.to_ascii_lowercase().ends_with(b".csv") => Csv::Write {
                name: name.to_vec(),
                text: Vec::new(),
                hidden,
            },
            _ => Csv::Closed,
        };
    }

    /// Writes the file if it was open for that. A file that the script forgets to close is
    /// written at the end or at a reset.
    pub(crate) fn close_csv(&mut self) {
        let Csv::Write {
            name,
            mut text,
            hidden,
        } = std::mem::take(&mut self.csv)
        else {
            return;
        };
        if hidden {
            text.iter_mut().for_each(|b| *b ^= KEY);
        }
        self.write_file(&name, &text);
    }

    fn read_values(&self, text: &[u8]) -> Vec<Vec<u8>> {
        let encoding = self.vm.dialect().encoding;
        let mut rest = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
        let mut values = Vec::new();
        if rest.is_empty() {
            return values;
        }
        let mut value = Vec::new();
        let (mut starts, mut quoted) = (true, false);
        while let Some(&byte) = rest.first() {
            let mut length = 1;
            match byte {
                b'"' if quoted && rest.get(1) == Some(&b'"') => {
                    value.push(b'"');
                    length = 2;
                }
                b'"' if quoted => quoted = false,
                b'"' if starts => quoted = true,
                b'\r' if !quoted && rest.get(1) == Some(&b'\n') => {}
                b',' | b'\n' if !quoted => values.push(std::mem::take(&mut value)),
                _ => {
                    // The second byte of a character can look like a mark.
                    length = encoding.char_len(byte).clamp(1, rest.len());
                    value.extend(&rest[..length]);
                }
            }
            starts = matches!(byte, b',' | b'\n') && !quoted;
            rest = &rest[length..];
        }
        values.push(value);
        values
    }
}

/// The number that a text starts with, or 0.
fn leading_number(text: &[u8]) -> i32 {
    let text = text.trim_ascii();
    let sign = usize::from(matches!(text.first(), Some(b'-' | b'+')));
    let digits = text[sign..].iter().take_while(|b| b.is_ascii_digit());
    let number = std::str::from_utf8(&text[..sign + digits.count()]);
    let number: i64 = number.unwrap_or_default().parse().unwrap_or(0);
    number.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

fn write_line(out: &mut Vec<u8>, values: &[ArgValue]) {
    for (i, value) in values.iter().enumerate() {
        if i > 0 {
            out.push(b',');
        }
        match value {
            ArgValue::Int(int) => out.extend(int.value.to_string().bytes()),
            ArgValue::Str(text) if text.value.iter().any(|b| b"\",\r\n".contains(b)) => {
                out.push(b'"');
                for &byte in &text.value {
                    if byte == b'"' {
                        out.push(byte);
                    }
                    out.push(byte);
                }
                out.push(b'"');
            }
            ArgValue::Str(text) => out.extend(&text.value),
            _ => {}
        }
    }
}
