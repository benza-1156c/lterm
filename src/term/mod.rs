//! Terminal core: PTY handling, emulation and key encoding.
//!
//! This module knows nothing about the UI. It only exposes plain data
//! structures ([`Snapshot`], [`Rgb`], [`TermEvent`]) that the `ui` layer
//! can draw and the `app` layer can orchestrate.

pub mod emulator;
pub mod keys;
pub mod pty;

pub use emulator::{CursorShape, Emulator, Snapshot};
pub use pty::{OutputSink, PtySession, Waker};

/// Color in the terminal's RGB space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Events emitted by the emulator while parsing output.
#[derive(Debug, Clone)]
pub enum TermEvent {
    /// OSC 0/2 window title.
    Title(String),
    /// The terminal wants to write a reply back to the PTY (e.g. DA, CPR).
    PtyWrite(String),
    /// New content is available.
    Wakeup,
    /// The terminal requested shutdown.
    Exit,
}
