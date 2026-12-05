use gh0st_core::keys::{Key, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    App(usize),
    Menu(usize),
    Chip(char),
}

pub fn pressed(code: u16, ch: Option<char>) -> Key {
    Key {
        code,
        ch,
        text: ch,
        state: State::Press,
        shift: false,
        ctrl: false,
        alt: false,
        fn_: false,
    }
}
