//! Coordinates framebuffer writes across boot, the UI, and shutdown.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::Path;

// Created by tmpfiles and owned by root:video. It lasts for one boot.
const STATE: &str = "/run/gh0st-panel.state";

/// The exclusive lock is released when the file is closed, even on exit.
pub struct PanelLock(File);

impl PanelLock {
    pub fn lock() -> io::Result<Self> {
        let file = open(Path::new(STATE))?;
        flock(&file, libc::LOCK_EX)?;
        Ok(Self(file))
    }

    pub fn try_lock() -> io::Result<Option<Self>> {
        try_lock_at(Path::new(STATE))
    }

    pub fn ui_has_drawn(&self) -> io::Result<bool> {
        Ok(self.state()? != 0)
    }

    pub fn ask_switch(&self) -> io::Result<bool> {
        Ok(self.state()? == b's')
    }

    pub fn mark_ui(&self, ask_switch: bool) -> io::Result<()> {
        self.0.write_all_at(if ask_switch { b"s" } else { b"u" }, 0)
    }

    fn state(&self) -> io::Result<u8> {
        let mut state = [0];
        self.0.read_at(&mut state, 0)?;
        Ok(state[0])
    }
}

/// Take over just before the UI's first frame. An older installation can
/// still run the UI without the splash handoff file.
pub fn claim_ui() -> Option<PanelLock> {
    match PanelLock::lock() {
        Ok(panel) => {
            if let Err(e) = panel.mark_ui(false) {
                eprintln!("gh0st panel: {e}");
            }
            Some(panel)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => {
            eprintln!("gh0st panel: {e}");
            None
        }
    }
}

fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

fn try_lock_at(path: &Path) -> io::Result<Option<PanelLock>> {
    let file = open(path)?;
    match flock(&file, libc::LOCK_EX | libc::LOCK_NB) {
        Ok(()) => Ok(Some(PanelLock(file))),
        Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(e),
    }
}

fn flock(file: &File, op: libc::c_int) -> io::Result<()> {
    loop {
        // SAFETY: flock operates on a descriptor owned by file.
        if unsafe { libc::flock(file.as_raw_fd(), op) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ui_excludes_splash_writes_and_leaves_its_shutdown_prompt() {
        let path = std::env::temp_dir().join(format!("gh0st-panel-lock-{}", std::process::id()));
        let _file = File::create(&path).unwrap();
        let first_frame = try_lock_at(&path).unwrap().unwrap();
        assert!(!first_frame.ui_has_drawn().unwrap());
        drop(first_frame);
        let ui = try_lock_at(&path).unwrap().unwrap();
        ui.mark_ui(false).unwrap();
        assert!(try_lock_at(&path).unwrap().is_none());
        assert!(!ui.ask_switch().unwrap());
        ui.mark_ui(true).unwrap();
        drop(ui);
        let shutdown = try_lock_at(&path).unwrap().unwrap();
        assert!(shutdown.ui_has_drawn().unwrap());
        assert!(shutdown.ask_switch().unwrap());
        std::fs::remove_file(path).unwrap();
    }
}
