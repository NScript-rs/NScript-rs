// SPDX-License-Identifier: GPL-2.0-or-later
// Search rules ported from ONScripter (NsaReader.cpp), Copyright (c) 2001-2019 Ogapee, and
// ONScripter-EN. All rights reserved.

use super::{Archive, ArchiveKind};
use crate::{KeyTable, Result, dir::GameDir};
use std::{fs::File, path::PathBuf};

/// Which numbered `.ns2` archive wins when a file is in more than one.
///
/// The open engines disagree, and the original has not been tested yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ns2Order {
    /// ogapee ONScripter: `00` first, stopping at the first missing number.
    #[default]
    AscendingUntilGap,
    /// ONScripter-EN: `99` first, gaps allowed, but `00` must exist.
    Descending,
}

#[derive(Debug, Clone, Default)]
pub struct ArchiveSetOptions {
    pub ns2_order: Ns2Order,
    /// Junk bytes before each NSA header, set by the `ns2` and `ns3` script commands.
    pub nsa_skip: u32,
    /// Needed for games whose archives are called `arc.___`.
    pub key_table: Option<KeyTable>,
    /// Directory of the archives inside the game directory, from the `nsadir` command.
    pub nsa_dir: Option<Vec<u8>>,
}

/// All archives of a game, in the order they are searched.
#[derive(Debug, Default)]
pub struct ArchiveSet {
    archives: Vec<(PathBuf, Archive<File>)>,
}

impl ArchiveSet {
    /// Opens every archive the game directory has. Having none is not an error.
    ///
    /// NS2 archives are searched first, then `patch\arc*.nsa`, then `arc*.nsa`, then
    /// `arc.sar`. This is ONScripter-EN's rule. ogapee ONScripter opens only one kind: SAR
    /// if there is an `arc.sar`, otherwise NS2, otherwise NSA. The two rules differ only
    /// for games that ship more than one kind.
    pub fn open(dir: &GameDir, options: &ArchiveSetOptions) -> Result<Self> {
        let mut set = Self::default();
        let mut prefix = options.nsa_dir.clone().unwrap_or_default();
        if !prefix.is_empty() && !prefix.ends_with(b"\\") && !prefix.ends_with(b"/") {
            prefix.push(b'\\');
        }
        let path = |name: String| dir.resolve(&[&prefix, name.as_bytes()].concat());

        let ns2: Vec<_> = (0..100).map(|n| path(format!("{n:02}.ns2"))).collect();
        match options.ns2_order {
            Ns2Order::AscendingUntilGap => {
                for path in ns2.into_iter().map_while(|p| p) {
                    set.add(path, ArchiveKind::Ns2, options.nsa_skip, options)?;
                }
            }
            Ns2Order::Descending if ns2[0].is_some() => {
                for path in ns2.into_iter().rev().flatten() {
                    set.add(path, ArchiveKind::Ns2, 0, options)?;
                }
            }
            Ns2Order::Descending => {}
        }

        let extension = if options.key_table.is_some() {
            "___"
        } else {
            "nsa"
        };
        for folder in ["patch\\", ""] {
            let names = std::iter::once(String::new()).chain((1..=9).map(|n| n.to_string()));
            let paths = names.map_while(|n| path(format!("{folder}arc{n}.{extension}")));
            for path in paths.collect::<Vec<_>>() {
                set.add(path, ArchiveKind::Nsa, options.nsa_skip, options)?;
            }
        }
        if let Some(path) = dir.resolve(b"arc.sar") {
            set.add(path, ArchiveKind::Sar, 0, options)?;
        }
        Ok(set)
    }

    /// Adds one archive after the existing ones, as the `arc` script command does.
    pub fn add(
        &mut self,
        path: PathBuf,
        kind: ArchiveKind,
        skip: u32,
        options: &ArchiveSetOptions,
    ) -> Result<()> {
        let archive = Archive::open(File::open(&path)?, kind, skip, options.key_table.clone())?;
        self.archives.push((path, archive));
        Ok(())
    }

    /// Adds the archives of `other` that are not in this set yet, to be searched last.
    pub fn append(&mut self, other: Self) {
        for (path, archive) in other.archives {
            if !self.archives.iter().any(|(known, _)| *known == path) {
                self.archives.push((path, archive));
            }
        }
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.archives.iter().any(|(_, a)| a.find(name).is_some())
    }

    /// Reads a file from the first archive that has it.
    pub fn read(&mut self, name: &[u8]) -> Result<Option<Vec<u8>>> {
        for (_, archive) in &mut self.archives {
            if let Some(index) = archive.find(name) {
                return archive.read(index).map(Some);
            }
        }
        Ok(None)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&PathBuf, &Archive<File>)> {
        self.archives.iter().map(|(path, archive)| (path, archive))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&PathBuf, &mut Archive<File>)> {
        self.archives
            .iter_mut()
            .map(|(path, archive)| (&*path, archive))
    }
}
