//! Wayland for gh0st: the wire format, a socket that fits one `poll` loop,
//! and the wlroots protocols the Desktop app needs from sway: windows
//! (`wlr-foreign-toplevel-management`), the display's power
//! (`wlr-output-power-management`), a virtual keyboard and pointer, the
//! session lock, idle, and windows of our own. No threads, no libwayland.
//!
//! Every length on the wire is checked on the way in, so a broken peer gets
//! an error, never a panic or a huge allocation. Nothing we bind sends file
//! descriptors; any that come are closed at once.

#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod conn;
pub mod desktop;
pub mod wire;

pub use conn::Conn;
pub use desktop::{
    Change, Client, Keys, Layer, LayerSpec, Pointer, SurfaceId, Window, WindowId, anchor,
};

use std::fmt;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// The peer broke the protocol.
    Invalid(&'static str),
    /// The compositor's fatal `wl_display.error`.
    Protocol {
        object: u32,
        code: u32,
        message: String,
    },
    /// The compositor closed the connection.
    Gone,
    /// A global we need is not offered.
    Missing(&'static str),
    /// No answer in time while connecting.
    Timeout,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Invalid(what) => write!(f, "protocol: {what}"),
            Error::Protocol {
                object,
                code,
                message,
            } => write!(
                f,
                "compositor error on object {object}, code {code}: {message}"
            ),
            Error::Gone => write!(f, "the compositor closed the connection"),
            Error::Missing(iface) => write!(f, "the compositor offers no {iface}"),
            Error::Timeout => write!(f, "the compositor did not answer"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
