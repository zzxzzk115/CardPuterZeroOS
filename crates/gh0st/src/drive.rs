//! `gh0st-helper drive mount|eject|tidy`: USB drives, for the shell and
//! Files. The caller names a kernel device and nothing else; everything
//! else is checked here again (`gh0st_core::drives`).
//!
//! - `drive mount NAME` mounts a part of a USB disk under
//!   `/run/media/<user>/` with fixed options, and prints `mounted PATH`,
//!   `skip` (nothing to show: a partition table, swap, an EFI partition) or
//!   `unsupported TYPE`. A part that won't mount read-write (write
//!   protected, a dirty NTFS) mounts read-only.
//! - `drive eject DISK` unmounts every part of DISK there, never lazily,
//!   then flushes the disk and takes it off the bus. A disk that won't
//!   leave the bus is still ejected: its writes are on it. A busy part exits 14
//!   with `busy NAME...` on stderr, the programs that hold it.
//! - `drive tidy` detaches what is mounted there from a device that is gone
//!   (pulled without Eject) and removes empty folders. It prints `gone
//!   NAME` for each.

use gh0st_core::drives::{self, Drive, Mount, Verdict};
use std::path::{Path, PathBuf};
use std::process::Command;

const USER_UID: u32 = 1000;
const SYS: &str = "/sys";
const MOUNTINFO: &str = "/proc/self/mountinfo";
/// Exit code for a drive in use.
pub const BUSY: i32 = 14;

fn mountinfo() -> String {
    std::fs::read_to_string(MOUNTINFO).unwrap_or_default()
}

fn say(line: &str) {
    println!("{line}");
}

/// The device user's name and ids.
fn user() -> Result<(String, u32, u32), String> {
    // SAFETY: getpwuid returns NULL or static storage, read at once; the
    // helper is single-threaded.
    unsafe {
        let pw = libc::getpwuid(USER_UID);
        if pw.is_null() {
            return Err("no device user".into());
        }
        let name = std::ffi::CStr::from_ptr((*pw).pw_name)
            .to_string_lossy()
            .into_owned();
        Ok((name, (*pw).pw_uid, (*pw).pw_gid))
    }
}

pub fn mount(name: &str) -> i32 {
    match try_mount(name) {
        Ok(line) => {
            say(&line);
            0
        }
        Err(e) => {
            eprintln!("gh0st-helper: {e}");
            1
        }
    }
}

fn try_mount(name: &str) -> Result<String, String> {
    let info = mountinfo();
    let part = drives::scan(Path::new(SYS), &info)
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| format!("{name}: not a USB drive"))?;
    if let Some(m) = drives::parse_mountinfo(&info)
        .into_iter()
        .find(|m| m.dev == part.dev)
    {
        return Ok(format!("mounted {}", m.point.display()));
    }
    let dev = format!("/dev/{name}");
    // blkid exits 2 when it finds nothing: that is a skip, not a failure.
    let out = Command::new("blkid")
        .args(["-p", "-o", "export", &dev])
        .output()
        .map_err(|e| format!("blkid: {e}"))?;
    let probe = drives::parse_blkid(&String::from_utf8_lossy(&out.stdout));
    let fs = match drives::verdict(&probe) {
        Verdict::Skip => return Ok("skip".into()),
        Verdict::Unsupported(t) => return Ok(format!("unsupported {t}")),
        Verdict::Mount(fs) => fs,
    };
    let (user, uid, gid) = user()?;
    let base = drives::base(&user);
    make_dir(Path::new(drives::BASE))?;
    make_dir(&base)?;
    let taken: Vec<String> = std::fs::read_dir(&base)
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    let label = if probe.label.is_empty() {
        part.model.clone()
    } else {
        probe.label
    };
    let point = base.join(drives::mount_name(&label, &taken));
    make_dir(&point)?;
    let data = fs.data(uid, gid);
    let first = sys_mount(&dev, &point, fs.kernel(), fs.read_only(), &data);
    let done = match first {
        Err(_) if !fs.read_only() => sys_mount(&dev, &point, fs.kernel(), true, &data),
        r => r,
    };
    if let Err(e) = done {
        let _ = std::fs::remove_dir(&point);
        return Err(format!("{dev}: {e}"));
    }
    Ok(format!("mounted {}", point.display()))
}

fn make_dir(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    match std::fs::DirBuilder::new().mode(0o755).create(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn eject(disk: &str) -> i32 {
    match try_eject(disk) {
        Ok(()) => {
            say("ejected");
            0
        }
        Err(Fail::Busy(names)) => {
            eprintln!("busy {}", names.join(" "));
            BUSY
        }
        Err(Fail::Other(e)) => {
            eprintln!("gh0st-helper: {e}");
            1
        }
    }
}

enum Fail {
    Busy(Vec<String>),
    Other(String),
}

fn try_eject(disk: &str) -> Result<(), Fail> {
    let other = Fail::Other;
    let info = mountinfo();
    let parts: Vec<_> = drives::scan(Path::new(SYS), &info)
        .into_iter()
        .filter(|p| p.disk == disk)
        .collect();
    if parts.is_empty() {
        return Err(other(format!("{disk}: not a USB drive")));
    }
    let (user, _, _) = user().map_err(other)?;
    let base = drives::base(&user);
    let devs: Vec<(u32, u32)> = parts.iter().map(|p| p.dev).collect();
    let mine = held(&drives::parse_mountinfo(&info), &devs, &base).map_err(other)?;
    for point in &mine {
        if let Err(e) = sys_umount(point, false) {
            if e.raw_os_error() == Some(libc::EBUSY) {
                let mut names = drives::holders(Path::new("/proc"), point);
                if names.is_empty() {
                    names.push("?".into());
                }
                return Err(Fail::Busy(names));
            }
            return Err(other(format!("{}: {e}", point.display())));
        }
        let _ = std::fs::remove_dir(point);
    }
    // SAFETY: sync takes no arguments.
    unsafe { libc::sync() };
    // Unmounted and flushed, the drive is safe to pull; one that stays on
    // the bus only keeps the hub awake.
    if let Err(e) = power_off(&Path::new(SYS).join("block").join(disk)) {
        eprintln!("gh0st-helper: {e}");
    }
    Ok(())
}

/// The mount points of `devs` under `base`. A part mounted anywhere else
/// is someone else's: the disk stays.
fn held(mounts: &[Mount], devs: &[(u32, u32)], base: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for m in mounts.iter().filter(|m| devs.contains(&m.dev)) {
        if m.point.parent() != Some(base) {
            return Err(format!("mounted at {}", m.point.display()));
        }
        // Inner mounts go first.
        out.insert(0, m.point.clone());
    }
    Ok(out)
}

/// Stops the disk and takes its USB device off the bus, so the hub can
/// sleep. A hub is never removed.
fn power_off(block: &Path) -> Result<(), String> {
    let delete = block.join("device/delete");
    let usb = usb_device(block);
    if delete.exists() {
        std::fs::write(&delete, "1").map_err(|e| format!("{}: {e}", delete.display()))?;
    }
    if let Some(dev) = usb {
        let remove = dev.join("remove");
        std::fs::write(&remove, "1").map_err(|e| format!("{}: {e}", remove.display()))?;
    }
    Ok(())
}

/// The USB device a block device hangs off: the nearest ancestor with an
/// `idVendor`, unless it is a hub (class 09).
fn usb_device(block: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(block).ok()?;
    let found = real
        .ancestors()
        .find(|a| a.join("idVendor").exists())?
        .to_path_buf();
    let class = std::fs::read_to_string(found.join("bDeviceClass")).unwrap_or_default();
    (class.trim() != "09").then_some(found)
}

pub fn tidy() -> i32 {
    let Ok((user, _, _)) = user() else {
        return 1;
    };
    let base = drives::base(&user);
    let info = mountinfo();
    for d in gone(&drives::mounts(&info, &base), Path::new(SYS)) {
        if sys_umount(&d.point, true).is_ok() {
            let _ = std::fs::remove_dir(&d.point);
            say(&format!("gone {}", d.name));
        }
    }
    // Folders left by a crash between mkdir and mount.
    let mounted: Vec<PathBuf> = drives::mounts(&mountinfo(), &base)
        .into_iter()
        .map(|d| d.point)
        .collect();
    if let Ok(dir) = std::fs::read_dir(&base) {
        for e in dir.flatten() {
            if !mounted.contains(&e.path()) {
                let _ = std::fs::remove_dir(e.path());
            }
        }
    }
    0
}

/// The drives whose device is no longer in `sys`.
fn gone(mounted: &[Drive], sys: &Path) -> Vec<Drive> {
    mounted
        .iter()
        .filter(|d| match d.device() {
            Some(n) => !sys.join("class/block").join(n).exists(),
            None => false,
        })
        .cloned()
        .collect()
}

#[cfg(target_os = "linux")]
fn sys_mount(dev: &str, point: &Path, fs: &str, ro: bool, data: &str) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |s: &[u8]| CString::new(s).map_err(|_| std::io::ErrorKind::InvalidInput);
    let (d, p, t, o) = (
        c(dev.as_bytes())?,
        c(point.as_os_str().as_bytes())?,
        c(fs.as_bytes())?,
        c(data.as_bytes())?,
    );
    let mut flags = libc::MS_NOSUID | libc::MS_NODEV;
    if ro {
        flags |= libc::MS_RDONLY;
    }
    // SAFETY: NUL-terminated strings that live across the call.
    let r = unsafe { libc::mount(d.as_ptr(), p.as_ptr(), t.as_ptr(), flags, o.as_ptr().cast()) };
    if r == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(target_os = "linux")]
fn sys_umount(point: &Path, detach: bool) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let p = std::ffi::CString::new(point.as_os_str().as_bytes())
        .map_err(|_| std::io::ErrorKind::InvalidInput)?;
    let flags = if detach { libc::MNT_DETACH } else { 0 };
    // SAFETY: a NUL-terminated path that lives across the call.
    if unsafe { libc::umount2(p.as_ptr(), flags) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "linux"))]
fn sys_mount(_: &str, _: &Path, _: &str, _: bool, _: &str) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(not(target_os = "linux"))]
fn sys_umount(_: &Path, _: bool) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(dev: (u32, u32), point: &str) -> Mount {
        Mount {
            dev,
            point: point.into(),
            fs: "vfat".into(),
            source: "/dev/sda1".into(),
            read_only: false,
        }
    }

    #[test]
    fn eject_takes_only_mounts_under_the_base() {
        let base = Path::new("/run/media/lol");
        let mounts = [
            m((8, 1), "/run/media/lol/A"),
            m((8, 2), "/run/media/lol/B"),
            m((8, 17), "/run/media/lol/C"),
        ];
        let got = held(&mounts, &[(8, 1), (8, 2)], base).unwrap();
        assert_eq!(
            got,
            [
                PathBuf::from("/run/media/lol/B"),
                PathBuf::from("/run/media/lol/A")
            ]
        );
        let elsewhere = [m((8, 1), "/run/media/lol/A"), m((8, 2), "/mnt/x")];
        assert!(held(&elsewhere, &[(8, 1), (8, 2)], base).is_err());
    }

    #[test]
    fn tidy_finds_drives_whose_device_is_gone() {
        let root = std::env::temp_dir().join(format!("gh0st-helper-tidy-{}", std::process::id()));
        std::fs::create_dir_all(root.join("class/block/sda1")).unwrap();
        let d = |name: &str, source: &str| Drive {
            name: name.into(),
            point: Path::new("/run/media/lol").join(name),
            source: source.into(),
            fs: "vfat".into(),
            read_only: false,
        };
        let mounted = [d("A", "/dev/sda1"), d("B", "/dev/sdb1"), d("C", "tmpfs")];
        let names: Vec<String> = gone(&mounted, &root).into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["B"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_hub_is_never_taken_off_the_bus() {
        let root = std::env::temp_dir().join(format!("gh0st-helper-usb-{}", std::process::id()));
        let stick = root.join("usb1/1-1/1-1.2");
        let block = stick.join("1-1.2:1.0/host0/block/sda");
        std::fs::create_dir_all(&block).unwrap();
        std::fs::write(root.join("usb1/1-1/idVendor"), "05e3").unwrap();
        std::fs::write(root.join("usb1/1-1/bDeviceClass"), "09\n").unwrap();
        std::fs::write(stick.join("idVendor"), "0951").unwrap();
        std::fs::write(stick.join("bDeviceClass"), "00\n").unwrap();
        let found = usb_device(&block).unwrap();
        assert_eq!(found, std::fs::canonicalize(&stick).unwrap());
        let bare = root.join("usb1/1-1/1-1:1.0/host1/block/sdb");
        std::fs::create_dir_all(&bare).unwrap();
        assert_eq!(usb_device(&bare), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
