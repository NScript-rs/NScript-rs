// SPDX-License-Identifier: GPL-2.0-or-later

//! The three compression methods used inside archives and for loose `.spb` and `.nbz` files.

mod bits;
mod lzss;
mod nbz;
mod spb;

pub use lzss::decode_lzss;
pub use nbz::decode_nbz;
pub(crate) use nbz::is_nbz;
pub use spb::decode_spb;
