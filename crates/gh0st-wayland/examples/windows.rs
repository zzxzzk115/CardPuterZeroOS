//! Lists and drives the windows of the compositor at `$WAYLAND_DISPLAY`:
//!
//!   windows                 list them
//!   windows watch           print each change until the compositor goes
//!   windows focus|close|min|max|restore ID
//!   windows power on|off
//!   windows type WORDS      lowercase letters, digits, space; Enter after
//!   windows point DX DY     move the pointer
//!   windows click left      press and release a button: left, right or middle
//!   windows lock SECONDS    lock the session that long, then unlock
//!   windows idle MS         watch for that long without input, and back
//!   windows window          a 4x test pattern; prints its keys until closed

use gh0st_wayland::{Change, Client, conn};
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(path) = conn::socket_path() else {
        eprintln!("windows: XDG_RUNTIME_DIR is not set");
        return ExitCode::FAILURE;
    };
    let mut c = match Client::connect(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("windows: {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let id = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok();
    let r = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => {
            list(&c);
            Ok(())
        }
        ["watch"] => watch(&mut c),
        ["globals"] => {
            for (iface, v) in c.globals() {
                println!("{iface} v{v}");
            }
            Ok(())
        }
        ["type", text] => type_text(&mut c, text),
        ["point", dx, dy] => match (dx.parse(), dy.parse()) {
            (Ok(x), Ok(y)) => c.pointer_move(x, y),
            _ => Ok(()),
        },
        ["click", which] => {
            let b = match *which {
                "right" => gh0st_wayland::desktop::BTN_RIGHT,
                "middle" => gh0st_wayland::desktop::BTN_MIDDLE,
                _ => gh0st_wayland::desktop::BTN_LEFT,
            };
            c.pointer_button(b, true)
                .and_then(|_| c.pointer_button(b, false))
        }
        ["lock", secs] => lock_for(&mut c, secs.parse().unwrap_or(3)),
        ["idle", ms] => c
            .watch_idle(ms.parse().unwrap_or(5000))
            .and_then(|_| watch(&mut c)),
        ["window"] => test_window(&mut c),
        ["power", "on"] => c.set_power(true),
        ["power", "off"] => c.set_power(false),
        [verb, w] if id(w).is_some() => {
            let w = id(w).unwrap_or_default();
            match *verb {
                "focus" => c.activate(w),
                "close" => c.close(w),
                "min" => c.set_minimized(w, true),
                "max" => c.set_maximized(w, true),
                "restore" => c.set_maximized(w, false),
                _ => {
                    eprintln!("windows: unknown verb {verb}");
                    return ExitCode::from(2);
                }
            }
        }
        _ => {
            eprintln!("usage: windows [watch | focus|close|min|max|restore ID | power on|off]");
            return ExitCode::from(2);
        }
    };
    // Wait until the compositor has it: it drops a client that hangs up
    // without reading what it sent.
    let r = r.and_then(|_| c.roundtrip());
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("windows: {e}");
            ExitCode::FAILURE
        }
    }
}

fn list(c: &Client) {
    println!(
        "power control: {}",
        if c.has_power() { "yes" } else { "no" }
    );
    for w in c.windows() {
        let mut flags = String::new();
        for (on, f) in [
            (w.activated, 'A'),
            (w.maximized, 'M'),
            (w.minimized, 'm'),
            (w.fullscreen, 'F'),
        ] {
            flags.push(if on { f } else { '-' });
        }
        println!("{:x}  {flags}  {:<20}  {}", w.id, w.app_id, w.title);
    }
}

fn watch(c: &mut Client) -> gh0st_wayland::Result<()> {
    list(c);
    loop {
        let mut pfd = libc::pollfd {
            fd: c.fd(),
            events: libc::POLLIN | if c.wants_write() { libc::POLLOUT } else { 0 },
            revents: 0,
        };
        // SAFETY: one pollfd we own.
        unsafe { libc::poll(&mut pfd, 1, -1) };
        for ch in c.dispatch()? {
            match ch {
                Change::Windows => {
                    println!("--");
                    list(c);
                }
                other => println!("{other:?}"),
            }
        }
    }
}

/// Types into the focused window through the virtual keyboard.
fn type_text(c: &mut Client, text: &str) -> gh0st_wayland::Result<()> {
    const ROWS: [(&str, u16); 4] = [
        ("1234567890", 2),
        ("qwertyuiop", 16),
        ("asdfghjkl", 30),
        ("zxcvbnm", 44),
    ];
    for ch in text.chars().chain(['\n']) {
        let code = match ch {
            ' ' => 57,
            '\n' => 28,
            _ => match ROWS
                .iter()
                .find_map(|(row, first)| row.find(ch).map(|i| first + i as u16))
            {
                Some(code) => code,
                None => continue,
            },
        };
        c.key(code, true)?;
        c.key(code, false)?;
    }
    Ok(())
}

/// Locks the session, holds it, unlocks.
fn lock_for(c: &mut Client, secs: u64) -> gh0st_wayland::Result<()> {
    c.lock()?;
    c.roundtrip()?;
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !c.is_locked() && std::time::Instant::now() < end {
        c.roundtrip()?;
    }
    println!("locked: {}", c.is_locked());
    std::thread::sleep(std::time::Duration::from_secs(secs));
    c.unlock()
}

/// A panel-sized pattern at 4x, as a panel app will show: bars and a
/// one-pixel grid, so the scaling shows plain.
fn test_window(c: &mut Client) -> gh0st_wayland::Result<()> {
    const W: u32 = 320;
    const H: u32 = 170;
    const S: u32 = 4;
    let id = c.open_window("Test pattern", "gh0st-test", (W * S, H * S), (W, H))?;
    let bars = [0x3ddc97, 0x88c0d0, 0xc3a6ff, 0xfe8019, 0xebbcba, 0x101418];
    loop {
        let mut pfd = libc::pollfd {
            fd: c.fd(),
            events: libc::POLLIN | if c.wants_write() { libc::POLLOUT } else { 0 },
            revents: 0,
        };
        // SAFETY: one pollfd we own.
        unsafe { libc::poll(&mut pfd, 1, -1) };
        for ch in c.dispatch()? {
            match ch {
                Change::WindowReady(w) | Change::WindowFree(w) if w == id => {
                    if let Some(px) = c.window_frame(id) {
                        for y in 0..H * S {
                            for x in 0..W * S {
                                let (sx, sy) = (x / S, y / S);
                                let grid = sx % 16 == 0 || sy % 16 == 0;
                                px[(y * W * S + x) as usize] = if grid {
                                    0xffffff
                                } else {
                                    bars[(sx * 6 / W) as usize]
                                };
                            }
                        }
                        c.present(id, 0..H * S)?;
                    }
                }
                Change::WindowClosed(w) if w == id => {
                    c.close_window(id)?;
                    return c.roundtrip();
                }
                Change::WindowKey(code, down) => {
                    println!("key {code} {}", if down { "down" } else { "up" })
                }
                Change::WindowFocus(_, on) => println!("focus {on}"),
                _ => {}
            }
        }
    }
}
