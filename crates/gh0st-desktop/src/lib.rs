//! The HDMI desktop: sway with the device's look, the apps that come with
//! it, and the Desktop app on the panel that runs it. `docs/desktop.md` is
//! its guide.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod app;
pub mod bar;
pub mod fake;
pub mod json;
pub mod keys;
pub mod lockscreen;
pub mod look;
pub mod menu;
pub mod panel;
pub mod real;
pub mod session;
pub mod sway;
pub mod topbar;
pub mod tree;
pub mod tv;
