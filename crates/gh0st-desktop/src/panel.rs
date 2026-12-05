//! A device app on the TV: its virtual panel and keyboard (`gh0st-vfb`,
//! `os/kernel/gh0st-vfb`), the window that shows the panel at a whole-number
//! scale, and the sandbox that puts the pair where the app looks for the
//! device's own.

use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::path::{Path, PathBuf};

pub const W: u32 = 320;
pub const H: u32 = 170;
const CONTROL: &str = "/dev/gh0st-vfb";
/// `_IOR('G', 1, struct gh0st_vfb_info)`: an s32 and 32 bytes.
const INFO: libc::c_ulong = 0x8024_4701;
/// The device keyboard's names, which stock apps open by path.
pub const KEYBOARD_BY_PATH: &str = "/dev/input/by-path/platform-3f804000.i2c-event";
pub const KEYBOARD_ALIAS: &str = "/dev/input/cardputer-zero-internal";

/// The scale a panel app's window takes on a display of `w` by `h`: the
/// largest whole number that leaves room for the bar and the gaps.
pub fn scale_for(w: u32, h: u32) -> u32 {
    let by_w = w.saturating_sub(24) / W;
    let by_h = h.saturating_sub(64) / H;
    by_w.min(by_h).clamp(1, 6)
}

/// A virtual panel and keyboard, for as long as this is open.
pub struct Pair {
    ctl: OwnedFd,
    pub fb: PathBuf,
    pub event: PathBuf,
    map: *const u16,
    map_len: usize,
    _fb_fd: OwnedFd,
}

impl Pair {
    /// Makes a pair. The keyboard's node may lag its device by a moment
    /// while udev makes it: wait up to half a second.
    pub fn open() -> std::io::Result<Pair> {
        let ctl = open(Path::new(CONTROL), libc::O_RDWR | libc::O_NONBLOCK)?;
        let mut info = [0u8; 36];
        // SAFETY: the ioctl fills 36 bytes, the size of info.
        if unsafe { libc::ioctl(ctl.as_raw_fd(), INFO as _, info.as_mut_ptr()) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let fb_n = i32::from_ne_bytes([info[0], info[1], info[2], info[3]]);
        let input: String = info[4..]
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| b as char)
            .collect();
        let fb = PathBuf::from(format!("/dev/fb{fb_n}"));
        let sys = Path::new("/sys/class/input").join(&input);
        let event = std::fs::read_dir(&sys)?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with("event"))
            .map(|n| PathBuf::from("/dev/input").join(n))
            .ok_or_else(|| std::io::Error::other("the panel's keyboard has no event node"))?;
        // The kernel makes the nodes root's; udev gives them to video and
        // input a moment later.
        let raced = |r: &std::io::Result<OwnedFd>| {
            matches!(r, Err(e) if matches!(e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied))
        };
        let mut fb_fd = Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        for _ in 0..50 {
            fb_fd = open(&fb, libc::O_RDONLY);
            // The app opens the keyboard as soon as it starts: it must be
            // openable before then.
            let kb = open(&event, libc::O_RDONLY | libc::O_NONBLOCK);
            if !raced(&fb_fd) && !raced(&kb) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let fb_fd = fb_fd?;
        let map_len = (W * H * 2) as usize;
        // SAFETY: a read-only shared mapping of the panel, unmapped in Drop.
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                map_len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fb_fd.as_raw_fd(),
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Pair {
            ctl,
            fb,
            event,
            map: map.cast(),
            map_len,
            _fb_fd: fb_fd,
        })
    }

    pub fn fd(&self) -> RawFd {
        self.ctl.as_raw_fd()
    }

    /// The rows that changed since the last call, merged; None if none.
    pub fn damage(&self) -> Option<(u32, u32)> {
        let mut out: Option<(u32, u32)> = None;
        loop {
            let mut b = [0u8; 8];
            // SAFETY: reading into a local buffer of its size.
            let n = unsafe { libc::read(self.fd(), b.as_mut_ptr().cast(), b.len()) };
            if n != 8 {
                return out;
            }
            let y0 = u32::from_ne_bytes([b[0], b[1], b[2], b[3]]);
            let y1 = u32::from_ne_bytes([b[4], b[5], b[6], b[7]]);
            out = Some(match out {
                Some((a, z)) => (a.min(y0), z.max(y1)),
                None => (y0, y1),
            });
        }
    }

    /// Types into the panel's keyboard: 1 down, 0 up.
    pub fn key(&self, code: u16, value: i32) {
        let mut b = [0u8; 8];
        b[0..2].copy_from_slice(&1u16.to_ne_bytes());
        b[2..4].copy_from_slice(&code.to_ne_bytes());
        b[4..8].copy_from_slice(&value.to_ne_bytes());
        // SAFETY: writing a local buffer of its size. A code the keyboard
        // doesn't have is refused, and that is all.
        unsafe { libc::write(self.fd(), b.as_ptr().cast(), b.len()) };
    }

    /// The panel's pixels, RGB565.
    pub fn pixels(&self) -> &[u16] {
        // SAFETY: the mapping holds W * H u16s and lives as long as self.
        unsafe { std::slice::from_raw_parts(self.map, (W * H) as usize) }
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        // SAFETY: unmapping what open mapped, once.
        unsafe { libc::munmap(self.map as *mut libc::c_void, self.map_len) };
    }
}

fn open(p: &Path, flags: i32) -> std::io::Result<OwnedFd> {
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
    // SAFETY: open with a NUL-terminated path; the fd is ours.
    let fd = unsafe { libc::open(c.as_ptr(), flags | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a new descriptor we own.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// The scale the panel takes in a window of `w` by `h`: the largest whole
/// number that fits, at least 1.
pub fn fit(w: u32, h: u32) -> u32 {
    (w / W).min(h / H).max(1)
}

/// The panel into a window of `dw` by `dh`, XRGB8888: at the largest whole
/// scale that fits, centred, the rest black.
pub fn draw(src: &[u16], dst: &mut [u32], dw: u32, dh: u32) {
    let (w, h) = (W as usize, H as usize);
    let (dw, dh) = (dw as usize, dh as usize);
    if src.len() < w * h || dst.len() < dw * dh {
        return;
    }
    let s = fit(dw as u32, dh as u32) as usize;
    let (pw, ph) = ((w * s).min(dw), (h * s).min(dh));
    let (x0, y0) = ((dw - pw) / 2, (dh - ph) / 2);
    dst[..dw * dh].fill(0);
    for y in 0..h {
        let top = (y0 + y * s) * dw + x0;
        if y0 + y * s >= dh {
            break;
        }
        let row = &src[y * w..(y + 1) * w];
        {
            let out = &mut dst[top..top + pw];
            for (x, &p) in row.iter().enumerate().take(pw / s) {
                let r = ((p >> 11) & 0x1f) as u32;
                let g = ((p >> 5) & 0x3f) as u32;
                let b = (p & 0x1f) as u32;
                let px = ((r << 3 | r >> 2) << 16) | ((g << 2 | g >> 4) << 8) | (b << 3 | b >> 2);
                out[x * s..(x + 1) * s].fill(px);
            }
        }
        for k in 1..s {
            if y0 + y * s + k >= dh {
                break;
            }
            dst.copy_within(top..top + pw, top + k * dw);
        }
    }
}

/// What a panel app's sandbox shows: the pair over the device's
/// framebuffers and keyboard, under every name apps open them by, and no
/// other display.
pub struct Layout {
    pub hide: Vec<PathBuf>,
    pub empty: Vec<PathBuf>,
    pub dirs: Vec<PathBuf>,
    pub devices: Vec<(PathBuf, PathBuf)>,
    pub symlinks: Vec<(PathBuf, PathBuf)>,
}

/// `keyboard` is the event node's name the device keyboard has now
/// (`event1`), so an app that opens it by number finds the pair there.
pub fn layout(fb: &Path, event: &Path, keyboard: &str, hide: Vec<PathBuf>) -> Layout {
    let input = Path::new("/dev/input");
    let mut devices = vec![
        (fb.to_path_buf(), PathBuf::from("/dev/fb0")),
        (fb.to_path_buf(), PathBuf::from("/dev/fb1")),
        (event.to_path_buf(), input.join(keyboard)),
    ];
    // Some stock apps open event3 by number.
    if keyboard != "event3" {
        devices.push((event.to_path_buf(), input.join("event3")));
    }
    Layout {
        hide,
        empty: vec![input.to_path_buf()],
        dirs: vec![input.join("by-path")],
        devices,
        symlinks: vec![
            (
                Path::new("..").join(keyboard),
                PathBuf::from(KEYBOARD_BY_PATH),
            ),
            (PathBuf::from(keyboard), PathBuf::from(KEYBOARD_ALIAS)),
        ],
    }
}

/// The device keyboard's event node name now, `event1`, from its by-path
/// link.
pub fn keyboard_node() -> String {
    std::fs::read_link(KEYBOARD_BY_PATH)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "event0".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_leaves_room_for_the_title_bar() {
        assert_eq!(scale_for(1280, 720), 3);
        assert_eq!(scale_for(1920, 1080), 5);
        assert_eq!(scale_for(800, 480), 2);
        assert_eq!(scale_for(320, 170), 1);
    }

    #[test]
    fn rgb565_widens_and_scales() {
        let mut src = vec![0u16; (W * H) as usize];
        src[0] = 0xf800; // red
        src[1] = 0x07e0; // green
        src[(W * H - 1) as usize] = 0x001f; // blue
        let (dw, dh) = (W * 2, H * 2);
        let mut dst = vec![0u32; (dw * dh) as usize];
        draw(&src, &mut dst, dw, dh);
        let dw = dw as usize;
        assert_eq!(dst[0], 0x00ff_0000);
        assert_eq!(dst[1], 0x00ff_0000);
        assert_eq!(dst[dw], 0x00ff_0000, "the row repeats");
        assert_eq!(dst[2], 0x0000_ff00);
        assert_eq!(*dst.last().unwrap(), 0x0000_00ff);
    }

    #[test]
    fn a_bigger_window_centres_the_panel_on_black() {
        let src = vec![0xffffu16; (W * H) as usize];
        // Room for 2 across, 3 down: 2 it is, with black above and below.
        let (dw, dh) = (W * 2 + 10, H * 3);
        let mut dst = vec![7u32; (dw * dh) as usize];
        draw(&src, &mut dst, dw, dh);
        let at = |x: u32, y: u32| dst[(y * dw + x) as usize];
        let y0 = (dh - H * 2) / 2;
        assert_eq!(at(0, 0), 0, "black around");
        assert_eq!(at(4, y0), 0, "left of the panel");
        assert_eq!(at(5, y0), 0x00ff_ffff, "the panel starts centred");
        assert_eq!(at(5 + W * 2 - 1, y0 + H * 2 - 1), 0x00ff_ffff);
        assert_eq!(at(5 + W * 2, y0), 0, "and ends");
        assert_eq!(at(dw / 2, dh - 1), 0);
        assert_eq!(fit(W - 1, H), 1, "never under 1");
    }

    #[test]
    fn the_pair_stands_in_for_every_name() {
        let l = layout(
            Path::new("/dev/fb2"),
            Path::new("/dev/input/event9"),
            "event1",
            vec!["/dev/fb0".into(), "/dev/fb1".into()],
        );
        let dst: Vec<_> = l
            .devices
            .iter()
            .map(|(_, d)| d.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            dst,
            [
                "/dev/fb0",
                "/dev/fb1",
                "/dev/input/event1",
                "/dev/input/event3"
            ]
        );
        assert!(
            l.devices
                .iter()
                .take(2)
                .all(|(s, _)| s == Path::new("/dev/fb2"))
        );
        assert_eq!(
            l.symlinks[0],
            (PathBuf::from("../event1"), PathBuf::from(KEYBOARD_BY_PATH))
        );
        assert_eq!(l.empty, [PathBuf::from("/dev/input")]);
        // When the keyboard is event3, it isn't bound twice.
        let l = layout(
            Path::new("/dev/fb2"),
            Path::new("/dev/input/event9"),
            "event3",
            vec![],
        );
        assert_eq!(l.devices.len(), 3);
    }
}
