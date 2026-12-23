// SPDX-License-Identifier: GPL-2.0-or-later

//! Running NScripter scripts.
//!
//! A [`Vm`] owns the variables and the position in the script. It runs jumps, calls, loops,
//! conditions, calculation and string commands by itself. Every other command, and all text,
//! is returned from [`Vm::run`] as an [`Event`] with its arguments evaluated. The host carries
//! it out, writes any results into the [`Memory`], and calls [`Vm::run`] again.
//!
//! The VM has no graphics, sound, clock or threads. Between two calls it holds still, so a
//! wait is only a host that does not call yet.
//!
//! Scripts are untrusted input. They can fail with an [`Error`], but not cause a panic, and a
//! script that loops without end gives control back with [`Event::Busy`].

mod calc;
mod error;
mod memory;
mod place;
mod text;
mod vm;

pub use error::{Error, Result};
pub use memory::Memory;
pub use place::{Place, SavedFrame};
pub use vm::{Event, Vm};
