use gh0st_core::backlight::Backlight;
use gh0st_core::config::{self, key, Value};
use gh0st_core::i18n::{set_language, Language};
use gh0st_core::panel_handoff::PanelLock;
use gh0st_ui::color::{Color, mix};
use gh0st_ui::display::{Display, Frames};
use gh0st_ui::fb::{self, Framebuffer};
use gh0st_ui::theme::{self, Theme, Tone};
use gh0st_ui::widgets::{self, Message};
use gh0st_ui::{Canvas, Rect};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

const SEGMENTS: usize = 8;
const SEGMENT_WIDTH: i32 = 7;
const SEGMENT_GAP: i32 = 3;
const SEGMENT_STEP: i32 = SEGMENT_WIDTH + SEGMENT_GAP;
pub(crate) const FRAME_MS: u64 = 85;
const PROFILE_CONFIG: &str = ".config/cardputerzero/config.json";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Boot,
    Shutdown,
    Restart,
}

impl Mode {
    fn note(self, ask_switch: bool) -> &'static str {
        match self {
            Self::Boot => "Starting",
            _ => crate::power::bye_note(self == Self::Restart, ask_switch),
        }
    }
}

pub(crate) fn draw(c: &mut Canvas, t: &Theme, note: &str) -> Rect {
    let screen = c.bounds();
    c.set_backdrop(None);
    c.fill(screen, t.c.bg);
    let body = Rect::new(screen.x, screen.y, screen.w, screen.h - 24);
    widgets::message(
        c,
        t,
        body,
        &Message {
            icon: widgets::LOGO,
            tone: Some(Tone::Info),
            text: gh0st_core::OS_NAME,
            note,
            keys: &[],
        },
    );
    let track = segment_track(c);
    draw_segments(c, t, track, None);
    track
}

pub(crate) fn segment_track(c: &Canvas) -> Rect {
    let screen = c.bounds();
    let width = SEGMENTS as i32 * SEGMENT_STEP - SEGMENT_GAP;
    Rect::new(
        screen.x + (screen.w - width) / 2,
        screen.bottom() - 28,
        width,
        4,
    )
}

pub(crate) fn phase(now: u64) -> i32 {
    (now / FRAME_MS % SEGMENTS as u64) as i32
}

pub(crate) fn draw_segments(c: &mut Canvas, t: &Theme, track: Rect, phase: Option<i32>) {
    legacy_segments(c, t, track, segment_colors(t, phase));
}

fn segment_colors(t: &Theme, phase: Option<i32>) -> [Color; SEGMENTS] {
    std::array::from_fn(|i| match phase.map(|head| (head - i as i32).rem_euclid(SEGMENTS as i32)) {
        Some(0) => t.c.accent,
        Some(1) => mix(t.c.border, t.c.accent, 160),
        Some(2) => mix(t.c.border, t.c.accent, 80),
        _ => t.c.border,
    })
}

fn legacy_segments(c: &mut Canvas, t: &Theme, track: Rect, colors: [Color; SEGMENTS]) {
    c.fill(track, t.c.bg);
    for (i, color) in colors.into_iter().enumerate() {
        c.round_rect(
            Rect::new(track.x + i as i32 * SEGMENT_STEP, track.y, SEGMENT_WIDTH, track.h),
            1,
            color,
        );
    }
}

/// One boot or shutdown animation, including the cached logo and title.
pub struct SegmentAnimation {
    track: Rect,
    #[cfg(feature = "mirui-experiment")]
    mirui: Option<crate::mirui_track::Track<SEGMENTS>>,
}

impl SegmentAnimation {
    pub fn new(c: &mut Canvas, t: &Theme, note: &str, _mirui: bool) -> Self {
        let track = draw(c, t, note);
        Self {
            track,
            #[cfg(feature = "mirui-experiment")]
            mirui: (_mirui && c.bounds().intersect(&track) == track).then(|| {
                crate::mirui_track::Track::new(track, SEGMENT_WIDTH, SEGMENT_GAP, t.c.bg)
            }),
        }
    }

    pub fn paint(&mut self, c: &mut Canvas, t: &Theme, phase: Option<i32>) -> Rect {
        let colors = segment_colors(t, phase);
        #[cfg(feature = "mirui-experiment")]
        if let Some(track) = &mut self.mirui {
            if track.paint(c, self.track, colors) {
                return self.track;
            }
            self.mirui = None;
        }
        legacy_segments(c, t, self.track, colors);
        self.track
    }
}

pub fn main(args: &[String]) -> i32 {
    let (mode, args) = match args {
        [flag, rest @ ..] if flag == "--shutdown" => (Mode::Shutdown, rest),
        [flag, rest @ ..] if flag == "--restart" => (Mode::Restart, rest),
        args => (Mode::Boot, args),
    };
    let sim = match args {
        [flag, dir] if flag == "--sim" => Some(Path::new(dir)),
        [] => None,
        _ => {
            eprintln!("usage: gh0st splash [--shutdown|--restart] [--sim DIR]");
            return 2;
        }
    };
    match run(mode, sim) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("gh0st splash: {e}");
            1
        }
    }
}

fn run(mode: Mode, sim: Option<&Path>) -> Result<(), String> {
    let shutdown_panel = if sim.is_none() && mode != Mode::Boot {
        Some(PanelLock::lock().map_err(|e| e.to_string())?)
    } else {
        None
    };
    let ask_switch = shutdown_panel
        .as_ref()
        .is_some_and(|p| p.ask_switch().unwrap_or(false));
    let preferences = if sim.is_some() {
        read_preferences(&config::default_path())
    } else {
        saved_preferences()
    };
    set_language(preferences.language);
    let t = Theme::new(theme::named(Some("Mint")));
    let mut c = crate::screen_canvas(&t);
    let mut display: Box<dyn Display> = match sim {
        Some(dir) => {
            Box::new(Frames::new(dir.into(), t.m.width, t.m.height).map_err(|e| e.to_string())?)
        }
        None => Box::new(panel(t.m.width, t.m.height)?),
    };
    let mut animation = SegmentAnimation::new(
        &mut c,
        &t,
        mode.note(ask_switch),
        cfg!(feature = "mirui-experiment") && std::env::var_os("GH0ST_MIRUI").is_some_and(|v| v == "1"),
    );
    let follow_boot = sim.is_none() && mode == Mode::Boot;
    let frames = if sim.is_some() {
        (2 * SEGMENTS) as usize
    } else {
        usize::MAX
    };
    for i in 0..frames {
        let now = if sim.is_some() {
            i as u64 * FRAME_MS
        } else {
            gh0st_core::rt::now_ms()
        };
        if !draw_next(
            &mut *display,
            &mut c,
            &t,
            &mut animation,
            i == 0,
            preferences.animations.then(|| phase(now)),
            follow_boot,
        )
        .map_err(|e| e.to_string())?
            || !preferences.animations
        {
            break;
        }
        if sim.is_none() {
            std::thread::sleep(Duration::from_millis(
                FRAME_MS - gh0st_core::rt::now_ms() % FRAME_MS,
            ));
        }
    }
    Ok(())
}

fn draw_next(
    d: &mut dyn Display,
    c: &mut Canvas,
    t: &Theme,
    animation: &mut SegmentAnimation,
    first: bool,
    phase: Option<i32>,
    follow_boot: bool,
) -> io::Result<bool> {
    let _frame = if follow_boot {
        let Some(file) = PanelLock::try_lock()? else {
            return Ok(false);
        };
        if file.ui_has_drawn()? {
            return Ok(false);
        }
        Some(file)
    } else {
        None
    };
    let track = animation.paint(c, t, phase);
    if first {
        d.flush_all(c);
    } else {
        d.flush(c, track);
    }
    Ok(true)
}

/// Detect a system shutdown rather than a restart of the UI service.
pub(crate) fn system_stopping() -> bool {
    use gh0st_dbus::{Conn, Message, Value};
    let Ok(mut c) = Conn::system() else {
        return false;
    };
    let m = Message::call(
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.DBus.Properties",
        "Get",
    )
    .arg(Value::str("org.freedesktop.systemd1.Manager"))
    .arg(Value::str("SystemState"));
    c.call(m, 1000).is_ok_and(|r| {
        r.body
            .first()
            .and_then(|v| v.inner().as_str())
            .is_some_and(|s| s == "stopping")
    })
}

struct Preferences {
    language: Language,
    animations: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::English,
            animations: true,
        }
    }
}

fn saved_preferences() -> Preferences {
    if Path::new("/var/lib/gh0st/setup").exists() {
        return read_preferences(&Path::new("/var/lib/gh0st/setup-home").join(PROFILE_CONFIG));
    }
    let Ok(accounts) = std::fs::read_to_string("/etc/passwd") else {
        return Preferences::default();
    };
    let home = accounts.lines().find_map(|account| {
        let mut fields = account.split(':').skip(2);
        if fields.next()? == "1000" {
            fields.nth(2)
        } else {
            None
        }
    });
    match home.map(Path::new).filter(|p| p.is_absolute()) {
        Some(home) => read_preferences(&home.join(PROFILE_CONFIG)),
        None => Preferences::default(),
    }
}

fn read_preferences(path: &Path) -> Preferences {
    let mut prefs = Preferences::default();
    // This runs as root before login. Read a bounded regular file only.
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    else {
        return prefs;
    };
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return prefs;
    }
    let mut input = String::new();
    if file.take(256 * 1024).read_to_string(&mut input).is_ok()
        && let Some(config) = config::parse(&input)
    {
        if let Some(Value::Str(code)) = config.get(key::LANGUAGE) {
            prefs.language = Language::from_code(code).unwrap_or_default();
        }
        if let Some(Value::Bool(on)) = config.get(key::ANIMATIONS) {
            prefs.animations = *on;
        }
    }
    prefs
}

fn panel(width: i32, height: i32) -> Result<Framebuffer, String> {
    // The modules have loaded, but udev may still be creating the LCD node.
    for _ in 0..20 {
        if let Ok(fb) = Framebuffer::open(&fb::find()) {
            if (fb.width, fb.height) == (width, height) {
                if let Some(bl) = Backlight::find(Path::new("/sys/class/backlight")) {
                    if bl.get().is_none_or(|level| level <= 1) {
                        let _ = bl.set(bl.raw(45));
                    }
                }
                return Ok(fb);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("Cardputer Zero LCD not ready".into())
}
