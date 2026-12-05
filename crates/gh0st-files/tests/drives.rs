//! USB drives in Places: a row per drive, Enter opens it, Eject runs the
//! helper and says what it answered, and a drive pulled out sends the
//! sides inside it back to Places.

use gh0st_app::secret::Keyring;
use gh0st_app::testing::Driver;
use gh0st_files::app::{Files, Options};
use gh0st_files::drives::{DriveRow, Drives};
use gh0st_files::fake::Fake;
use std::cell::RefCell;
use std::os::fd::RawFd;
use std::path::PathBuf;
use std::rc::Rc;

/// The driver reaps any child of the process, so tests that run jobs take
/// turns: one test's reap would take another's helper.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Fixture {
    _turn: std::sync::MutexGuard<'static, ()>,
    dir: PathBuf,
    rows: Rc<RefCell<Vec<DriveRow>>>,
    /// The pipe's write end: a byte is mountinfo changing.
    poke: RawFd,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("log"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    /// The drive is gone from mountinfo.
    fn pull(&self) {
        self.rows.borrow_mut().clear();
        // SAFETY: writes one byte to our own pipe.
        unsafe { libc::write(self.poke, b"x".as_ptr().cast(), 1) };
    }
}

/// Files over a home and a drive called KINGSTON; Eject runs `eject` in sh
/// with `$LOG` to append to.
fn files(name: &str, eject: &str) -> (Driver, Fixture) {
    let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir =
        std::env::temp_dir().join(format!("gh0st-files-drives-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let point = dir.join("media/KINGSTON");
    std::fs::create_dir_all(point.join("DCIM")).unwrap();
    std::fs::write(point.join("notes.txt"), b"hi").unwrap();
    let rows = Rc::new(RefCell::new(vec![DriveRow {
        name: "KINGSTON".into(),
        point,
        disk: "sda".into(),
        read_only: false,
        free: Some(1 << 30),
    }]));
    let mut fds = [0; 2];
    // SAFETY: pipe(2) fills a two-int array.
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    // SAFETY: fcntl on our own read end.
    unsafe { libc::fcntl(fds[0], libc::F_SETFL, libc::O_NONBLOCK) };
    let script = format!("echo \"$*\" >> '{}'; {eject}", dir.join("log").display());
    let drives = Drives::fake(
        rows.clone(),
        fds[0],
        vec!["sh".into(), "-c".into(), script, "sh".into()],
    );
    let page = Files::with(Options {
        home,
        data: Some(dir.join("data")),
        engine: Box::new(Fake::new()),
        keyring: Keyring::over(None),
        pick: None,
        drives,
    });
    let mut d = Driver::new(page);
    d.frame();
    (
        d,
        Fixture {
            _turn: turn,
            dir,
            rows,
            poke: fds[1],
        },
    )
}

fn keys(d: &mut Driver, script: &str) {
    for line in script.lines() {
        d.keys(line);
        d.frame();
    }
}

// Places on side B: Home, Card, KINGSTON, Recent, Trash, Add server.
const TO_DRIVE: &str = "tab\nx\nx";

#[test]
fn the_drive_row_opens_the_drive() {
    let (mut d, _f) = files("open", "exit 0");
    keys(&mut d, TO_DRIVE);
    keys(&mut d, "enter");
    assert_eq!(d.title(), "B · KINGSTON");
    keys(&mut d, "enter");
    assert_eq!(d.title(), "B · KINGSTON/DCIM");
}

#[test]
fn eject_runs_the_helper_and_says_it_is_safe() {
    let (mut d, f) = files("eject", "exit 0");
    keys(&mut d, TO_DRIVE);
    keys(&mut d, "6");
    d.jobs(3000);
    d.frame();
    assert_eq!(f.log(), ["drive eject sda"]);
    assert_eq!(d.toast(), Some("KINGSTON is safe to remove"));
}

#[test]
fn a_busy_drive_names_who_holds_it_and_tries_again() {
    let (mut d, f) = files("busy", "echo busy gh0st-media sh >&2; exit 14");
    keys(&mut d, TO_DRIVE);
    keys(&mut d, "6");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.dialog().map(|x| x.0), Some("KINGSTON is in use"));
    keys(&mut d, "enter");
    d.jobs(3000);
    assert_eq!(f.log().len(), 2);
}

#[test]
fn eject_from_inside_the_drive_goes_back_to_places_first() {
    let (mut d, f) = files("inside", "exit 0");
    keys(&mut d, TO_DRIVE);
    keys(&mut d, "enter\nenter");
    assert_eq!(d.title(), "B · KINGSTON/DCIM");
    // Eject the drive, first in the menu's Places group, from its end.
    keys(&mut d, "8\nfn+n\nf\nf\nf\nf\nf\nf\nenter");
    assert_eq!(d.title(), "B · Places");
    d.jobs(3000);
    assert_eq!(f.log(), ["drive eject sda"]);
}

#[test]
fn a_pull_seen_after_a_reload_still_sends_the_side_back() {
    let (mut d, f) = files("reload", "exit 0");
    // Side A in Places, which a reload reads again; B inside the drive.
    keys(&mut d, "esc");
    keys(&mut d, TO_DRIVE);
    keys(&mut d, "enter");
    f.pull();
    // Back in front, Files lists its folders again before the wake.
    d.pause();
    d.resume();
    d.frame();
    d.pump(50);
    d.frame();
    assert_eq!(d.title(), "B · Places");
}

#[test]
fn a_pulled_drive_sends_its_side_back_to_places() {
    let (mut d, f) = files("pulled", "exit 0");
    keys(&mut d, TO_DRIVE);
    keys(&mut d, "enter\nenter");
    f.pull();
    d.pump(50);
    d.frame();
    assert_eq!(d.title(), "B · Places");
    assert_eq!(d.toast(), Some("KINGSTON was removed"));
}

#[test]
fn delete_on_a_drive_is_for_good() {
    let (mut d, _f) = files("delete", "exit 0");
    keys(&mut d, TO_DRIVE);
    keys(&mut d, "enter\nx\nx\ndelete");
    assert_eq!(d.dialog().map(|x| x.0), Some("Delete for good?"));
}
