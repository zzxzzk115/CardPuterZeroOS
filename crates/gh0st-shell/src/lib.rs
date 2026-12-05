//! The shell: the home screen and everything it owns while no app is open.

// Release builds abort on a panic, and here a panic takes the screen with it.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod askpass;
pub mod drives;
pub mod hold;
pub mod home;
pub mod lock;
pub mod motion;
mod mouse;
#[cfg(feature = "mirui-experiment")]
mod mirui_track;
pub mod notices;
pub mod overlay;
pub mod power;
pub mod prompt;
pub mod run;
pub mod services;
pub mod sound;
pub mod splash;
pub mod switcher;
pub mod tasks;

fn screen_canvas(theme: &gh0st_ui::Theme) -> gh0st_ui::Canvas {
    let canvas = gh0st_ui::Canvas::new(theme.m.width, theme.m.height);
    #[cfg(feature = "mirui-experiment")]
    let canvas = {
        let mut canvas = canvas;
        canvas.set_mirui(mirui_requested());
        canvas
    };
    canvas
}

#[cfg(feature = "mirui-experiment")]
fn mirui_requested() -> bool {
    std::env::var_os("GH0ST_MIRUI").is_some_and(|value| value == "1")
}
