//! NUX Mighty Plug Pro (NMP-03) support.
//!
//! The crate is split so both the CLI and the GUI use the same protocol code:
//!
//! - [`protocol`] raw SysEx framing and message ids
//! - [`midi`] WinRT MIDI transport
//! - [`preset`] preset read/write/commit and CC replay
//! - [`ir`] impulse-response conversion and upload
//! - [`dfu`] NUX firmware container parser
//! - [`dump`] read-only JSON capture

pub mod dfu;
pub mod dump;
pub mod effects;
pub mod ir;
pub mod midi;
pub mod preset;
pub mod protocol;
