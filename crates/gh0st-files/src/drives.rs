//! USB drives in Places. The shell mounts a drive when it is plugged in
//! (`gh0st_core::drives`); Files lists what is mounted under
//! `/run/media/<user>/`, hears mounts come and go through mountinfo, and
//! ejects a drive through `gh0st-helper drive eject`.

use std::cell::RefCell;
use std::os::fd::{AsRawFd, RawFd};
use std::path::PathBuf;
use std::rc::Rc;

/// One drive, as a Places row shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveRow {
    pub name: String,
    pub point: PathBuf,
    /// The disk Eject takes off the bus, `sda`: every part of it goes.
    pub disk: String,
    pub read_only: bool,
    /// Bytes the user may still write.
    pub free: Option<u64>,
}

enum Kind {
    None,
    System {
        mountinfo: Option<std::fs::File>,
        base: PathBuf,
    },
    /// Tests: rows they change, and a pipe they write to when they do.
    Fake {
        rows: Rc<RefCell<Vec<DriveRow>>>,
        wake: RawFd,
    },
}

pub struct Drives {
    kind: Kind,
    helper: Vec<String>,
}

impl Drives {
    /// No drives: fixtures and the mockups' default.
    pub fn none() -> Drives {
        Drives {
            kind: Kind::None,
            helper: Vec::new(),
        }
    }

    pub fn system() -> Drives {
        // SAFETY: getuid has no failure mode.
        let uid = unsafe { libc::getuid() };
        let Some(user) = gh0st_core::password::user_name(uid) else {
            return Drives::none();
        };
        Drives {
            kind: Kind::System {
                mountinfo: std::fs::File::open("/proc/self/mountinfo").ok(),
                base: gh0st_core::drives::base(&user),
            },
            helper: vec!["pkexec".into(), "/usr/libexec/gh0st-helper".into()],
        }
    }

    /// Rows a test holds, read again each time `wake` is readable; Eject
    /// runs `helper` with `drive eject DISK` after it.
    pub fn fake(rows: Rc<RefCell<Vec<DriveRow>>>, wake: RawFd, helper: Vec<String>) -> Drives {
        Drives {
            kind: Kind::Fake { rows, wake },
            helper,
        }
    }

    /// The fd to watch, and whether to watch it for POLLPRI (mountinfo).
    pub fn watch(&self) -> Option<(RawFd, bool)> {
        match &self.kind {
            Kind::None => None,
            Kind::System { mountinfo, .. } => mountinfo.as_ref().map(|f| (f.as_raw_fd(), true)),
            Kind::Fake { wake, .. } => Some((*wake, false)),
        }
    }

    /// Empties a test's pipe. mountinfo needs nothing: its poll re-arms.
    pub fn drain(&self) {
        if let Kind::Fake { wake, .. } = &self.kind {
            let mut buf = [0u8; 64];
            // SAFETY: reads into a stack buffer of its own size.
            while unsafe { libc::read(*wake, buf.as_mut_ptr().cast(), buf.len()) } > 0 {}
        }
    }

    /// The drives mounted now, in mount order.
    pub fn read(&self) -> Vec<DriveRow> {
        match &self.kind {
            Kind::None => Vec::new(),
            Kind::Fake { rows, .. } => rows.borrow().clone(),
            Kind::System { base, .. } => {
                use gh0st_core::drives;
                let info = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
                let sys = std::path::Path::new("/sys");
                drives::mounts(&info, base)
                    .into_iter()
                    .filter_map(|d| {
                        let disk = drives::disk_of(sys, &info, d.device()?)?;
                        let free = gh0st_app::system::writable_mb(&d.point).map(|mb| mb << 20);
                        Some(DriveRow {
                            name: d.name,
                            point: d.point,
                            disk,
                            read_only: d.read_only,
                            free,
                        })
                    })
                    .collect()
            }
        }
    }

    /// The command that ejects `disk`.
    pub fn eject_argv(&self, disk: &str) -> Vec<String> {
        let mut v = self.helper.clone();
        v.extend(["drive".into(), "eject".into(), disk.into()]);
        v
    }
}
