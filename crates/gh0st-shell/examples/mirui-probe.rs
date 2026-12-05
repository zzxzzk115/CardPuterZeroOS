//! Identical launcher and full-screen motion workloads for both rasterizers.

use gh0st_core::i18n::{set_language, tr, Language};
use gh0st_shell::home::{Entry, Home, Icon, Layout};
use gh0st_shell::splash::SegmentAnimation;
use gh0st_ui::color::hex;
use gh0st_ui::fb::{self, Framebuffer};
use gh0st_ui::theme::{self, Theme};
use gh0st_ui::widgets::{Battery, Net, Status};
use gh0st_ui::{snapshot, Canvas, Rect};
use std::error::Error;
use std::hint::black_box;
use std::path::Path;
use std::time::{Duration, Instant};

const WARMUP: usize = 40;

struct Panel {
    display: Framebuffer,
    previous: Canvas,
}

impl Panel {
    fn open(canvas: &Canvas) -> Result<Self, Box<dyn Error>> {
        let mut display = Framebuffer::open(&fb::find())?;
        if (display.width, display.height) != (canvas.width(), canvas.height()) {
            return Err("expected the 320 × 170 handheld panel".into());
        }
        if !display.present() {
            return Err("the panel driver did not acknowledge GH0ST_FBIO_PRESENT".into());
        }
        let mut previous = canvas.clone();
        display.read_into(&mut previous);
        Ok(Self { display, previous })
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.display.flush_all(&self.previous);
        self.display.present();
    }
}

fn launcher(theme: &Theme) -> Home {
    let entries = [
        ("Terminal", "square-terminal"),
        ("Settings", "settings"),
        ("Store", "shopping-bag"),
        ("Camera", "camera"),
        ("Files", "folder"),
        ("Music", "music"),
        ("Recorder", "mic"),
        ("Updates", "download"),
        ("Alarm", "clock"),
    ]
    .into_iter()
    .map(|(name, symbol)| Entry {
        id: name.to_ascii_lowercase(),
        name: tr(name).into(),
        note: String::new(),
        icon: Icon::System { name: symbol },
        count: 0,
        folder: String::new(),
        is_folder: false,
    })
    .collect();
    Home::new(entries, &[], Layout::List, theme)
}

fn bands(canvas: &mut Canvas, frame: usize) {
    let white = hex("#ffffff");
    let black = hex("#000000");
    let (background, stripe) = if frame % 2 == 0 {
        (white, black)
    } else {
        (black, white)
    };
    canvas.fill(canvas.bounds(), background);
    for x in (0..canvas.width() / 2).step_by(32) {
        canvas.fill(Rect::new(x, 0, 16, canvas.height()), stripe);
    }
    for y in (0..canvas.height()).step_by(32) {
        canvas.fill(
            Rect::new(canvas.width() / 2, y, canvas.width() / 2, 16),
            stripe,
        );
    }
}

fn durations(label: &str, times: &mut [Duration]) {
    times.sort_unstable();
    let ms = |duration: Duration| duration.as_secs_f64() * 1_000.0;
    let at = |percent| ms(times[(times.len() - 1) * percent / 100]);
    println!(
        "{label}_ms p50={:.4} p95={:.4} p99={:.4} max={:.4}",
        at(50),
        at(95),
        at(99),
        at(100)
    );
}

fn process_cpu() -> std::io::Result<Duration> {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: time is writable for the entire clock_gettime call.
    if unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut time) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(Duration::new(time.tv_sec as u64, time.tv_nsec as u32))
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [backend, scene, language, samples, options @ ..] = args.as_slice() else {
        return Err("usage: mirui-probe legacy|mirui launcher|splash|bands en|zh-CN SAMPLES [--panel | --png PATH]".into());
    };
    let mirui = match backend.as_str() {
        "legacy" => false,
        "mirui" => true,
        _ => return Err("expected legacy or mirui".into()),
    };
    if !matches!(scene.as_str(), "launcher" | "splash" | "bands") {
        return Err("expected launcher, splash or bands".into());
    }
    set_language(Language::from_code(language).ok_or("expected en or zh-CN")?);
    let (panel, png) = match options {
        [] => (false, None),
        [flag] if flag == "--panel" => (true, None),
        [flag, path] if flag == "--png" => (false, Some(Path::new(path))),
        _ => return Err("expected --panel or --png PATH".into()),
    };
    let samples: usize = samples.parse()?;
    if samples == 0 || samples > if panel { 400 } else { 50_000 } {
        return Err("samples must be 1–400 on the panel or 1–50000 off-screen".into());
    }
    let theme = Theme::new(theme::named(Some("Mint")));
    let mut canvas = Canvas::new(theme.m.width, theme.m.height);
    canvas.set_mirui(mirui);
    let mut panel = panel.then(|| Panel::open(&canvas)).transpose()?;
    let mut home = launcher(&theme);
    let mut splash =
        (scene == "splash").then(|| SegmentAnimation::new(&mut canvas, &theme, "Starting", mirui));
    let status = Status {
        dock: &[],
        front: Some(0),
        icon: "",
        title: "",
        context: "",
        tabs: &[],
        front_tab: 0,
        item: None,
        clock: "14:32",
        battery: Some(Battery {
            percent: 81,
            charging: false,
        }),
        net: Net::Wifi(3),
        bluetooth: true,
        notices: 2,
    };
    let mut render = Vec::with_capacity(samples);
    let mut present = Vec::with_capacity(samples);
    let mut total = Vec::with_capacity(samples);
    let mut rows = 0;
    let mut cpu_start = Duration::ZERO;
    for frame in 0..(WARMUP + samples) {
        if frame == WARMUP {
            cpu_start = process_cpu()?;
        }
        let now = frame as u64 * 20;
        let start = Instant::now();
        let dirty = if scene == "launcher" {
            if frame % 8 == 0 {
                let direction = if (frame / 64) % 2 == 0 { 1 } else { -1 };
                home.move_by(0, direction, now);
            }
            home.draw(&mut canvas, &theme, &status, now);
            home.settle(now);
            canvas.bounds()
        } else if let Some(splash) = &mut splash {
            let track = splash.paint(&mut canvas, &theme, Some((frame % 8) as i32));
            if frame == 0 {
                canvas.bounds()
            } else {
                track
            }
        } else {
            bands(&mut canvas, frame);
            canvas.bounds()
        };
        black_box(&canvas);
        let drawn = Instant::now();
        let mut changed = 0;
        if let Some(panel) = &mut panel {
            changed = panel.display.flush(&canvas, dirty);
            if changed != 0 && !panel.display.present() {
                return Err("panel present failed".into());
            }
        }
        let end = Instant::now();
        if frame >= WARMUP {
            render.push(drawn - start);
            present.push(end - drawn);
            total.push(end - start);
            rows += changed;
        }
    }
    let cpu_ms = (process_cpu()? - cpu_start).as_secs_f64() * 1_000.0;
    let proc_status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak_rss = proc_status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:")?.split_whitespace().next())
        .unwrap_or("unavailable");
    if let Some(path) = png {
        snapshot::write_png(&canvas, path, 1)?;
    }
    println!("backend={backend} scene={scene} language={language} samples={samples} panel={} changed_rows={rows}", panel.is_some());
    durations("render", &mut render);
    println!("process_cpu_ms={cpu_ms:.3} peak_rss_kib={peak_rss}");
    if panel.is_some() {
        durations("flush_present", &mut present);
        durations("total", &mut total);
    }
    Ok(())
}
