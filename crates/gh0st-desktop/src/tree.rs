//! What sway's tree (`get_tree`) tells the bar: the workspaces, the
//! windows on each in the order they sit, which has focus, which float or
//! fill the TV, and the layout the focused window sits in. Windows go by
//! sway's container ids, never mixed with Wayland's window handles.

use crate::json::Value;

/// A container's id in sway's tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Side by side.
    SplitH,
    /// One above the other.
    SplitV,
    Stacked,
    Tabbed,
}

impl Layout {
    fn from_sway(s: &str) -> Option<Layout> {
        Some(match s {
            "splith" => Layout::SplitH,
            "splitv" => Layout::SplitV,
            "stacked" => Layout::Stacked,
            "tabbed" => Layout::Tabbed,
            _ => return None,
        })
    }

    /// The word sway's `layout` command takes.
    pub fn sway(self) -> &'static str {
        match self {
            Layout::SplitH => "splith",
            Layout::SplitV => "splitv",
            Layout::Stacked => "stacking",
            Layout::Tabbed => "tabbed",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Con {
    pub id: ConId,
    pub title: String,
    pub app_id: String,
    pub workspace: i32,
    pub focused: bool,
    pub floating: bool,
    pub fullscreen: bool,
    pub urgent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Workspace {
    pub num: i32,
    pub windows: usize,
    pub urgent: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    pub workspaces: Vec<Workspace>,
    /// Every window, workspace by workspace, in the order they sit.
    pub windows: Vec<Con>,
    /// The workspace on the TV.
    pub current: i32,
    /// The layout around the focused window, or the workspace's own.
    pub layout: Layout,
}

impl Tree {
    pub fn focused(&self) -> Option<&Con> {
        self.windows.iter().find(|w| w.focused)
    }

    /// The windows on the workspace shown.
    pub fn here(&self) -> impl Iterator<Item = &Con> {
        self.windows
            .iter()
            .filter(move |w| w.workspace == self.current)
    }
}

/// Reads a `get_tree` reply. None if it isn't one.
pub fn read(root: &Value) -> Option<Tree> {
    if root.str("type") != Some("root") {
        return None;
    }
    let mut t = Tree {
        workspaces: Vec::new(),
        windows: Vec::new(),
        current: 1,
        layout: Layout::SplitH,
    };
    let mut focused_layout = None;
    for output in root.arr("nodes") {
        // sway's scratchpad lives on a pretend output.
        if output.str("name").is_none_or(|n| n.starts_with("__")) {
            continue;
        }
        let current = output.str("current_workspace");
        for ws in output.arr("nodes") {
            if ws.str("type") != Some("workspace") {
                continue;
            }
            let num = ws.num("num").map_or(-1, |n| n as i32);
            let own = ws
                .str("layout")
                .and_then(Layout::from_sway)
                .unwrap_or(Layout::SplitH);
            if current.is_some() && ws.str("name") == current {
                t.current = num;
                if focused_layout.is_none() {
                    focused_layout = Some(own);
                }
            }
            let before = t.windows.len();
            let mut w = Walk {
                out: &mut t.windows,
                num,
                focused_layout: None,
            };
            for n in ws.arr("nodes") {
                w.node(n, own, false);
            }
            for n in ws.arr("floating_nodes") {
                w.node(n, own, true);
            }
            if let Some(l) = w.focused_layout {
                focused_layout = Some(l);
            }
            let mine = &t.windows[before..];
            t.workspaces.push(Workspace {
                num,
                windows: mine.len(),
                urgent: mine.iter().any(|c| c.urgent),
            });
        }
    }
    if let Some(l) = focused_layout {
        t.layout = l;
    }
    Some(t)
}

struct Walk<'a> {
    out: &'a mut Vec<Con>,
    num: i32,
    /// The layout around the focused tiled window, once found.
    focused_layout: Option<Layout>,
}

impl Walk<'_> {
    fn node(&mut self, n: &Value, parent: Layout, floating: bool) {
        let kids = n.arr("nodes");
        let floats = n.arr("floating_nodes");
        // A window holds an app: a pid, an app id or an X11 class.
        let app = n
            .str("app_id")
            .or_else(|| n.get("window_properties").and_then(|p| p.str("class")));
        if kids.is_empty() && floats.is_empty() && (app.is_some() || n.num("pid").is_some()) {
            let focused = n.bool("focused");
            if focused && !floating {
                self.focused_layout = Some(parent);
            }
            self.out.push(Con {
                id: ConId(n.num("id").unwrap_or(-1.0) as i64),
                title: n.str("name").unwrap_or_default().to_string(),
                app_id: app.unwrap_or_default().to_string(),
                workspace: self.num,
                focused,
                floating,
                fullscreen: n.num("fullscreen_mode").is_some_and(|m| m > 0.0),
                urgent: n.bool("urgent"),
            });
            return;
        }
        let own = n
            .str("layout")
            .and_then(Layout::from_sway)
            .unwrap_or(parent);
        for k in kids {
            self.node(k, own, floating);
        }
        for k in floats {
            self.node(k, own, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Tree {
        let v = crate::json::parse(include_bytes!("../tests/fixtures/tree.json")).unwrap();
        read(&v).unwrap()
    }

    #[test]
    fn a_real_tree_gives_workspaces_windows_and_focus() {
        let t = fixture();
        assert_eq!(t.current, 1);
        let nums: Vec<(i32, usize)> = t.workspaces.iter().map(|w| (w.num, w.windows)).collect();
        assert_eq!(
            nums,
            [(1, 4), (2, 2), (3, 1)],
            "the scratchpad is no workspace"
        );
        let here: Vec<&str> = t.here().map(|w| w.app_id.as_str()).collect();
        assert_eq!(here, ["mousepad", "foot", "pcmanfm", "gh0st-test"]);
        let f = t.focused().unwrap();
        assert_eq!((f.app_id.as_str(), f.floating), ("gh0st-test", true));
        assert!(
            t.windows
                .iter()
                .any(|w| w.app_id == "pcmanfm" && w.floating)
        );
        assert!(
            !t.windows
                .iter()
                .any(|w| w.app_id == "mousepad" && w.floating)
        );
    }

    #[test]
    fn titles_layouts_and_full_screen_come_through() {
        let t = fixture();
        assert!(t.windows.iter().any(|w| w.title == "two words \"quoted\""));
        let full: Vec<i32> = t
            .windows
            .iter()
            .filter(|w| w.fullscreen)
            .map(|w| w.workspace)
            .collect();
        assert_eq!(full, [3]);
        // A floating window has focus: the workspace's own layout shows.
        assert_eq!(t.layout, Layout::SplitH);
    }

    #[test]
    fn a_focused_tab_reports_its_tabbed_parent() {
        let text = br#"{"type": "root", "nodes": [{"name": "HDMI-A-1",
            "current_workspace": "2", "nodes": [{"type": "workspace", "name": "2",
            "num": 2, "layout": "splith", "nodes": [{"type": "con", "layout": "tabbed",
            "nodes": [{"id": 11, "app_id": "foot", "name": "a", "focused": true},
            {"id": 12, "app_id": "foot", "name": "b"}]}], "floating_nodes": []}]}]}"#;
        let t = read(&crate::json::parse(text).unwrap()).unwrap();
        assert_eq!(t.current, 2);
        assert_eq!(t.layout, Layout::Tabbed);
        assert_eq!(t.focused().map(|w| w.id), Some(ConId(11)));
    }

    #[test]
    fn anything_but_a_root_is_none() {
        assert_eq!(read(&Value::Obj(vec![])), None);
    }
}
