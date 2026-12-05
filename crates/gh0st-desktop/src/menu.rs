//! The desktop's root menu: a right click on the background, or Alt+Space.
//! It lists the apps that come with the desktop and are installed.

use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub label: &'static str,
    /// Its desktop id's stem: its sandbox's and cgroup's name, and the key
    /// its switches in config.json go under.
    pub id: &'static str,
    /// The program to run, an absolute path checked before listing.
    pub program: &'static str,
    pub args: &'static [&'static str],
}

/// The preinstalled apps, in menu order.
pub const APPS: &[Entry] = &[
    Entry {
        label: "Terminal",
        id: "foot",
        program: "/usr/bin/foot",
        args: &[],
    },
    Entry {
        label: "Files",
        id: "pcmanfm",
        program: "/usr/bin/pcmanfm",
        args: &[],
    },
    Entry {
        label: "Browser",
        id: "netsurf-gtk",
        program: "/usr/bin/netsurf-gtk",
        args: &[],
    },
    Entry {
        label: "Text editor",
        id: "org.xfce.mousepad",
        program: "/usr/bin/mousepad",
        args: &[],
    },
    Entry {
        label: "Word processor",
        id: "abiword",
        program: "/usr/bin/abiword",
        args: &[],
    },
    Entry {
        label: "Spreadsheet",
        id: "org.gnumeric.gnumeric",
        program: "/usr/bin/gnumeric",
        args: &[],
    },
    Entry {
        label: "Media player",
        id: "mpv",
        program: "/usr/bin/mpv",
        // The VPU decodes H.264; `auto-copy` never picks it. Under a pixman
        // compositor GL would be llvmpipe, so draw through shared memory.
        args: &[
            "--player-operation-mode=pseudo-gui",
            "--hwdec=v4l2m2m-copy",
            "--vo=wlshm",
        ],
    },
    Entry {
        label: "Pictures",
        id: "imv",
        program: "/usr/bin/imv-wayland",
        // The Pictures folder and those in it; see `expand_arg`.
        args: &["-r", "~/Pictures"],
    },
];

/// An argument as the app gets it: `~/X` is X in `home`, or `home` itself
/// when X isn't there, so a viewer always has somewhere to open.
pub fn expand_arg(arg: &str, home: &Path) -> std::ffi::OsString {
    match arg.strip_prefix("~/") {
        Some(rest) => {
            let p = home.join(rest);
            if p.is_dir() { p } else { home.to_path_buf() }.into_os_string()
        }
        None => arg.into(),
    }
}

/// The entries whose program is there.
pub fn installed(root: &Path) -> Vec<Entry> {
    APPS.iter()
        .filter(|e| root.join(e.program.trim_start_matches('/')).is_file())
        .cloned()
        .collect()
}

/// The device's icon for a desktop app or its window, by app id or
/// program.
pub fn icon_for(app_id: &str, program: &str) -> &'static str {
    let id = format!("{app_id} {program}").to_lowercase();
    const ICONS: &[(&str, &str)] = &[
        ("foot", "square-terminal"),
        ("pcmanfm", "folder"),
        ("netsurf", "globe"),
        ("mousepad", "file-text"),
        ("abiword", "file-text"),
        ("gnumeric", "layout-grid"),
        ("zathura", "file"),
        ("imv", "images"),
        ("mpv", "film"),
    ];
    ICONS
        .iter()
        .find(|(k, _)| id.contains(k))
        .map_or("monitor", |(_, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_argument_falls_back_to_home() {
        let home = std::env::temp_dir().join(format!("gh0st-desktop-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).expect("mkdir");
        assert_eq!(expand_arg("-r", &home), "-r");
        assert_eq!(expand_arg("~/Pictures", &home), home.as_os_str());
        std::fs::create_dir_all(home.join("Pictures")).expect("mkdir");
        assert_eq!(
            expand_arg("~/Pictures", &home),
            home.join("Pictures").as_os_str()
        );
        std::fs::remove_dir_all(&home).expect("cleanup");
    }

    #[test]
    fn lists_only_installed_programs() {
        let root = std::env::temp_dir().join(format!("gh0st-desktop-menu-{}", std::process::id()));
        std::fs::create_dir_all(root.join("usr/bin")).expect("mkdir");
        std::fs::write(root.join("usr/bin/foot"), "").expect("write");
        let got = installed(&root);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].label, "Terminal");
        std::fs::remove_dir_all(&root).expect("cleanup");
    }
}
