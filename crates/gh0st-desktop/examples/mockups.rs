//! The Desktop app's screens over a fake TV, into mockups/desktop. Run from
//! the workspace root:
//!
//!     cargo run -p gh0st-desktop --example mockups

use gh0st_app::Options;
use gh0st_app::testing::Driver;
use gh0st_core::status::Net;
use gh0st_desktop::app::App;
use gh0st_desktop::bar::{
    Bar, Group, Item, Menu, Part, Pick, Status, Task, Win, WsButton, power_menu, window_menu,
};
use gh0st_desktop::fake::Fake;
use gh0st_desktop::menu::APPS;
use gh0st_desktop::tree::Layout;
use gh0st_ui::canvas::Canvas;
use gh0st_ui::color::rgb;
use gh0st_ui::geom::Rect;
use gh0st_ui::snapshot;
use gh0st_ui::theme::{self, Palette, TV, Theme};
use gh0st_ui::wallpaper;
use std::path::{Path, PathBuf};

const WINDOWS: &[(&str, &str)] = &[
    ("foot", "lol@zero: ~/projects"),
    ("org.xfce.mousepad", "notes.md - Mousepad"),
    ("netsurf-gtk", "Raspberry Pi - Wikipedia"),
    ("abiword", "Letter.odt - AbiWord"),
];

struct Scene {
    name: &'static str,
    keys: &'static str,
    make: fn() -> App,
}

fn app(tv: Fake) -> App {
    App::with_apps(Box::new(tv), APPS.to_vec())
}

const SCENES: &[Scene] = &[
    Scene {
        name: "01-unplugged",
        keys: "",
        make: || app(Fake::unplugged()),
    },
    Scene {
        name: "02-off",
        keys: "",
        make: || app(Fake::new()),
    },
    Scene {
        name: "03-failed",
        keys: "",
        make: || {
            let mut f = Fake::new();
            f.error = Some("The desktop didn't start: no display".into());
            app(f)
        },
    },
    Scene {
        name: "04-windows",
        keys: "",
        make: || app(Fake::running(WINDOWS)),
    },
    Scene {
        name: "05-no-windows",
        keys: "",
        make: || app(Fake::running(&[])),
    },
    Scene {
        name: "06-menu",
        keys: "8",
        make: || app(Fake::running(WINDOWS)),
    },
    Scene {
        name: "07-apps",
        keys: "",
        make: || app(Fake::running(WINDOWS)).showing_apps(),
    },
    Scene {
        name: "08-keys-on-tv",
        keys: "",
        make: || app(Fake::running(WINDOWS)).showing_tv(false),
    },
    Scene {
        name: "09-mouse-on-tv",
        keys: "",
        make: || app(Fake::running(WINDOWS)).showing_tv(true),
    },
];

fn each_scene(mut each: impl FnMut(&str, &mut Driver)) {
    for s in SCENES {
        let mut d = Driver::with((s.make)(), Options { closable: false });
        d.wait(50);
        for step in s.keys.split('\n').filter(|k| !k.is_empty()) {
            d.keys(step);
            d.wait(50);
        }
        d.wait(100);
        each(s.name, &mut d);
    }
}

fn save(d: &mut Driver, out: &Path, name: &str) {
    d.save(&out.join(format!("{name}.png"))).expect("png");
}

/// What the TV shows in a mockup.
#[derive(Clone, Copy, PartialEq)]
enum Tv {
    /// Windows, one under the pointer, an app still opening.
    Bar,
    /// No window: the bar says how to open the menu.
    Empty,
    /// The menu open, with the Windows column.
    Menu,
    /// The menu narrowed by typing.
    Search,
    /// A window's own menu, from a right click on its button.
    WindowMenu,
    /// Power: Lock and Stop desktop.
    Power,
}

/// The TV at 720p: the wallpaper, two tiled windows as sway draws them,
/// the bar, and the menu when the scene has it.
fn tv(p: &Palette, scene: Tv) -> Canvas {
    let (w, h) = (1280, 720);
    let t = Theme::new(*p);
    let mut c = Canvas::new(w, h);
    if let Some(pic) = wallpaper::builtin("aurora", p, w as usize, h as usize) {
        let px: Vec<_> = pic
            .px
            .iter()
            .map(|[r, g, b]| rgb(*r as u8, *g as u8, *b as u8))
            .collect();
        c.blit565(0, 0, w, h, w as usize, &px);
    }
    let windows: &[(&str, &str)] = if scene == Tv::Empty { &[] } else { WINDOWS };
    // Windows as sway draws them: cards in 6 px gaps, 1 px borders, the
    // focused one in accent, no title bars.
    let gap = 6;
    let n = windows.len().min(2) as i32;
    for i in 0..n {
        let cw = (w - gap * (n + 1)) / n.max(1);
        let r = Rect::new(
            gap + i * (cw + gap),
            TV.bar_h + gap,
            cw,
            h - TV.bar_h - 2 * gap,
        );
        c.fill(r, p.bg);
        c.stroke_round_rect(r, 0, if i == 0 { p.accent } else { p.border });
    }
    let mut b = Bar::new(w);
    b.tasks = windows
        .iter()
        .enumerate()
        .map(|(i, (app, title))| Task {
            id: Win::Handle(0xff00_0000 + i as u32),
            title: title.to_string(),
            app_id: app.to_string(),
            focused: i == 0,
            fullscreen: false,
            floating: false,
            urgent: false,
        })
        .collect();
    b.status = Status {
        clock: "18:42".into(),
        battery: Some((81, false)),
        net: Net::Wifi(3),
        bluetooth: true,
    };
    // sway's tree: four workspaces, the first two with windows, tiled
    // side by side; the keys on the TV.
    b.layout = Some(Layout::SplitH);
    b.current = 1;
    b.workspaces = vec![
        WsButton {
            num: 1,
            windows: true,
            urgent: false,
        },
        WsButton {
            num: 2,
            windows: true,
            urgent: false,
        },
    ];
    b.keys_on_tv = Some(true);
    let menu = matches!(scene, Tv::Menu | Tv::Search);
    b.menu_open = menu;
    let popup = match scene {
        Tv::WindowMenu => Some((
            Part::Task(b.tasks[0].id),
            window_menu(&b.tasks[0], b.current, true),
        )),
        Tv::Power => Some((Part::Power, power_menu())),
        _ => None,
    };
    b.popup = popup.as_ref().map(|(p, _)| *p);
    if scene == Tv::Bar {
        b.hover = Some(Part::Task(Win::Handle(0xff00_0002)));
        b.opening = vec!["Spreadsheet".into()];
    }
    let mut bc = Canvas::new(w, TV.bar_h);
    b.draw(&mut bc, &t);
    c.blit565(0, 0, w, TV.bar_h, w as usize, bc.pixels());
    if let Some((part, mut list)) = popup {
        list.selected = 1;
        let at = b.rect_of(part).unwrap_or_default();
        let (lw, lh) = list.size();
        let x = if at.x + lw <= w - TV.gap {
            at.x
        } else {
            at.right() - lw
        };
        let mut lc = Canvas::new(lw, lh);
        list.draw(&mut lc, &t);
        c.blit565(x, TV.bar_h + TV.gap, lw, lh, lw as usize, lc.pixels());
    }
    if menu {
        let desktop = APPS
            .iter()
            .map(|e| Item {
                label: e.label.into(),
                icon: gh0st_desktop::menu::icon_for("", e.program).into(),
                pick: Pick::Desktop(e.id),
            })
            .collect();
        let device = DEVICE
            .iter()
            .map(|(file, name)| Item {
                label: name.to_string(),
                icon: "monitor".into(),
                pick: Pick::Device(file.to_string()),
            })
            .collect();
        let mut windows: Vec<Item> = b
            .tasks
            .iter()
            .map(|t| Item {
                label: t.title.clone(),
                icon: gh0st_desktop::menu::icon_for(&t.app_id, "").into(),
                pick: Pick::Window(t.id),
            })
            .collect();
        for (label, icon, pick) in [
            ("Float or tile", "copy", Pick::Float),
            ("Full screen", "maximize", Pick::Fullscreen),
            ("Close window", "x", Pick::CloseWindow),
        ] {
            windows.push(Item {
                label: label.into(),
                icon: icon.into(),
                pick,
            });
        }
        let mut m = Menu::new(
            vec![
                Group {
                    title: "Desktop",
                    items: desktop,
                    folded: false,
                },
                Group {
                    title: "Device",
                    items: device,
                    folded: true,
                },
                Group {
                    title: "Windows",
                    items: windows,
                    folded: true,
                },
            ],
            h - TV.bar_h - 2 * TV.gap,
        );
        if scene == Tv::Search {
            for ch in "te".chars() {
                m.type_char(ch);
            }
        } else {
            // The Device row's submenu open, a row in it current.
            m.open_sub(1);
            m.selected = gh0st_desktop::bar::SUB + 2;
        }
        let (mw, mh) = m.size();
        let mut mc = Canvas::new(mw, mh);
        m.draw(&mut mc, &t);
        c.blit565(TV.gap, TV.bar_h + TV.gap, mw, mh, mw as usize, mc.pixels());
    }
    c
}

const SCENES_TV: &[(&str, Tv)] = &[
    ("10-tv-bar", Tv::Bar),
    ("11-tv-menu", Tv::Menu),
    ("12-tv-search", Tv::Search),
    ("13-tv-empty", Tv::Empty),
    ("14-tv-window-menu", Tv::WindowMenu),
    ("15-tv-power", Tv::Power),
];

const DEVICE: &[(&str, &str)] = &[
    ("settings.desktop", "Settings"),
    ("store.desktop", "Store"),
    ("terminal.desktop", "Terminal"),
    ("files.desktop", "Files"),
    ("camera.desktop", "Camera"),
    ("recorder.desktop", "Rec"),
    ("pixelaces.desktop", "Pixel Aces"),
    ("pocketfish.desktop", "PocketFish"),
    ("keyboard.desktop", "Keyboard"),
    ("text.desktop", "Text"),
];

fn main() {
    let out = PathBuf::from("mockups/desktop");
    std::fs::create_dir_all(&out).expect("mockups dir");
    each_scene(|name, d| save(d, &out, name));
    let p = theme::named(None);
    for &(name, scene) in SCENES_TV {
        snapshot::write_png(&tv(&p, scene), &out.join(format!("{name}.png")), 1).expect("png");
    }
    println!("wrote {}", out.display());
}

/// The TV's bar and menu, in every palette, under the design lint.
#[test]
fn the_tv_keeps_the_design_rules() {
    gh0st_ui::lint::start();
    for p in theme::PALETTES {
        for &(_, scene) in SCENES_TV {
            tv(p, scene);
        }
    }
    let found = gh0st_ui::lint::take();
    gh0st_ui::lint::stop();
    assert!(found.is_empty(), "{found:#?}");
}

/// The mockups are the fixtures: every scene, in every palette, under the
/// design lint.
#[test]
fn every_scene_keeps_the_design_rules() {
    let mut found = Vec::new();
    each_scene(|name, d| {
        for p in gh0st_app::gfx::theme::PALETTES {
            d.palette(p.name);
            found.extend(
                d.lint()
                    .into_iter()
                    .map(|f| format!("{name} {}: {f}", p.name)),
            );
        }
    });
    assert!(found.is_empty(), "{found:#?}");
}
