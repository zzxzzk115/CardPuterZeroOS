//! What the Desktop app asks of the compositor: the windows, with their
//! titles and states, focus, close, minimize and maximize for each (sway
//! ignores the last two), and the display's
//! power. Connecting takes two round trips; after that `dispatch` reads
//! whatever came and never blocks.

use crate::conn::Conn;
use crate::wire::{Args, Message, Writer};
use crate::{Error, Result};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

const DISPLAY: u32 = 1;
/// Ids the server makes start here; ours stay below.
const SERVER_IDS: u32 = 0xff00_0000;
/// A title or app id longer than this is cut: the panel shows a line.
const MAX_TEXT: usize = 256;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// More windows than this is a compositor gone wrong, not a desktop.
const MAX_WINDOWS: usize = 512;

const TOPLEVEL_MANAGER: &str = "zwlr_foreign_toplevel_manager_v1";
const POWER_MANAGER: &str = "zwlr_output_power_manager_v1";
const SEAT: &str = "wl_seat";
const OUTPUT: &str = "wl_output";
const VIRTUAL_KEYBOARD: &str = "zwp_virtual_keyboard_manager_v1";
const SESSION_LOCK: &str = "ext_session_lock_manager_v1";
const IDLE: &str = "ext_idle_notifier_v1";
const VIRTUAL_POINTER: &str = "zwlr_virtual_pointer_manager_v1";

/// The keyboard the Desktop app types with: US on evdev codes. The
/// device's own layers (Fn, Sym) are the kernel driver's, so its codes come
/// here final. NUL-terminated, as the compositor reads it.
pub const KEYMAP: &str = "xkb_keymap {\n\
    xkb_keycodes { include \"evdev+aliases(qwerty)\" };\n\
    xkb_types { include \"complete\" };\n\
    xkb_compat { include \"complete\" };\n\
    xkb_symbols { include \"pc+us+inet(evdev)\" };\n\
};\n\0";

/// XKB's modifier bits in the `complete` types: Shift, Control, Mod1 (Alt),
/// Mod4 (Super).
fn modifier_bit(code: u32) -> u32 {
    match code {
        42 | 54 => 1,
        29 | 97 => 1 << 2,
        56 | 100 => 1 << 3,
        125 | 126 => 1 << 6,
        _ => 0,
    }
}

/// Pointer buttons, as Linux names them.
pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;
pub const BTN_MIDDLE: u32 = 0x112;

/// A window's handle, unique while the window is open.
pub type WindowId = u32;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Window {
    pub id: WindowId,
    pub title: String,
    pub app_id: String,
    pub maximized: bool,
    pub minimized: bool,
    /// Focused.
    pub activated: bool,
    pub fullscreen: bool,
}

/// What `dispatch` saw change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// A window opened, closed, or changed title or state.
    Windows,
    /// The display went on or off.
    Power { on: bool },
    /// The compositor refused a power change.
    PowerFailed,
    /// The session is locked: the outputs show black, and no app gets
    /// input.
    Locked,
    /// The compositor refused the lock, or ended it.
    LockFailed,
    /// No input reached the session for the timeout `watch_idle` set
    /// (true), or input came again (false). An app inhibiting idle, a
    /// playing video, holds it off.
    Idle(bool),
    /// A window of ours may be drawn now.
    WindowReady(SurfaceId),
    /// Its close button, or the window menu's Close.
    WindowClosed(SurfaceId),
    /// The compositor gave a buffer back: a frame waiting may go.
    WindowFree(SurfaceId),
    /// A window of ours got the keyboard (true) or lost it.
    WindowFocus(SurfaceId, bool),
    /// A key into the window of ours that has focus, by Linux code.
    WindowKey(u16, bool),
    /// The pointer over a surface of ours.
    Pointer(SurfaceId, Pointer),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Registry,
    Callback,
    Manager,
    Handle,
    Seat,
    Output,
    PowerManager,
    Power,
    Keyboard,
    Pointer,
    Bound,
    Lock,
    Idle,
    WmBase,
    XdgSurface,
    Toplevel,
    Layer,
    LockSurface,
    Buffer,
    SeatKeyboard,
    SeatPointer,
    /// Surfaces and pools: events we don't use.
    Plain,
}

struct Global {
    name: u32,
    interface: String,
    version: u32,
}

struct Output {
    global: u32,
    /// Our wl_output for it.
    id: u32,
    power: Option<u32>,
}

struct Lock {
    id: u32,
    locked: bool,
}

struct Slot {
    shown: Window,
    next: Window,
    /// After its first `done`: a window with no title yet isn't listed.
    ready: bool,
}

pub struct Client {
    conn: Conn,
    next_id: u32,
    objects: HashMap<u32, Kind>,
    globals: Vec<Global>,
    manager: Option<u32>,
    seat: Option<u32>,
    power_manager: Option<u32>,
    outputs: Vec<Output>,
    /// In the order the windows opened.
    slots: Vec<Slot>,
    done_syncs: Vec<u32>,
    setup: bool,
    keyboard: Option<u32>,
    pointer: Option<u32>,
    /// Keys the virtual keyboard holds down.
    held: Vec<u32>,
    mods: u32,
    epoch: Instant,
    lock_manager: Option<u32>,
    lock: Option<Lock>,
    idle_notifier: Option<u32>,
    idle: Option<u32>,
    shell: Option<window::Shell>,
    windows_ours: Vec<window::Win>,
    seat_keyboard: Option<u32>,
    seat_pointer: Option<u32>,
    /// The cursor shape device on the seat's pointer.
    cursor: Option<u32>,
    /// The surface of ours under the pointer.
    pointer_on: Option<SurfaceId>,
}

impl Client {
    /// Connects to the compositor at `path` and reads what it has.
    pub fn connect(path: &Path) -> Result<Client> {
        Client::start(Conn::connect(path)?)
    }

    /// Takes an open connection: binds what we need and reads the windows
    /// open now. Blocks for at most a few seconds.
    pub fn start(conn: Conn) -> Result<Client> {
        let mut c = Client {
            conn,
            next_id: 2,
            objects: HashMap::new(),
            globals: Vec::new(),
            manager: None,
            seat: None,
            power_manager: None,
            outputs: Vec::new(),
            slots: Vec::new(),
            done_syncs: Vec::new(),
            setup: true,
            keyboard: None,
            pointer: None,
            held: Vec::new(),
            mods: 0,
            epoch: Instant::now(),
            lock_manager: None,
            lock: None,
            idle_notifier: None,
            idle: None,
            shell: None,
            windows_ours: Vec::new(),
            seat_keyboard: None,
            seat_pointer: None,
            cursor: None,
            pointer_on: None,
        };
        let registry = c.new_id(Kind::Registry);
        c.send(Writer::new(DISPLAY, 1).uint(registry))?;
        c.roundtrip()?;
        let wanted = |c: &Client, iface: &str| {
            c.globals
                .iter()
                .find(|g| g.interface == iface)
                .map(|g| (g.name, g.version))
        };
        let (name, version) =
            wanted(&c, TOPLEVEL_MANAGER).ok_or(Error::Missing(TOPLEVEL_MANAGER))?;
        c.manager = Some(c.bind(
            registry,
            name,
            TOPLEVEL_MANAGER,
            version.min(3),
            Kind::Manager,
        )?);
        if let Some((name, _)) = wanted(&c, SEAT) {
            c.seat = Some(c.bind(registry, name, SEAT, 1, Kind::Seat)?);
        }
        if let Some((name, _)) = wanted(&c, POWER_MANAGER) {
            c.power_manager = Some(c.bind(registry, name, POWER_MANAGER, 1, Kind::PowerManager)?);
        }
        let outputs: Vec<u32> = c
            .globals
            .iter()
            .filter(|g| g.interface == OUTPUT)
            .map(|g| g.name)
            .collect();
        for name in outputs {
            c.add_output(registry, name)?;
        }
        if let (Some((name, _)), Some(_)) = (wanted(&c, IDLE), c.seat) {
            c.idle_notifier = Some(c.bind(registry, name, IDLE, 1, Kind::Bound)?);
        }
        if let (Some((comp, cv)), Some((shm, _)), Some((wm, _))) = (
            wanted(&c, window::COMPOSITOR),
            wanted(&c, window::SHM),
            wanted(&c, window::WM_BASE),
        ) && cv >= 4
        {
            let optional = |c: &mut Client, iface: &'static str, min: u32| match wanted(c, iface) {
                Some((name, v)) if v >= min => {
                    c.bind(registry, name, iface, min, Kind::Bound).map(Some)
                }
                _ => Ok(None),
            };
            let decoration = optional(&mut c, window::DECORATION, 1)?;
            // Version 4 for on-demand keyboard focus.
            let layer_shell = optional(&mut c, window::LAYER_SHELL, 4)?;
            let cursor_shape = optional(&mut c, window::CURSOR_SHAPE, 1)?;
            let viewporter = optional(&mut c, window::VIEWPORTER, 1)?;
            let single_pixel = optional(&mut c, window::SINGLE_PIXEL, 1)?;
            c.shell = Some(window::Shell {
                compositor: c.bind(registry, comp, window::COMPOSITOR, 4, Kind::Bound)?,
                shm: c.bind(registry, shm, window::SHM, 1, Kind::Bound)?,
                wm_base: c.bind(registry, wm, window::WM_BASE, 1, Kind::WmBase)?,
                decoration,
                layer_shell,
                cursor_shape,
                viewporter,
                single_pixel,
            });
        }
        if let Some((name, _)) = wanted(&c, SESSION_LOCK) {
            c.lock_manager = Some(c.bind(registry, name, SESSION_LOCK, 1, Kind::Bound)?);
        }
        if let Some(seat) = c.seat {
            if let Some((name, _)) = wanted(&c, VIRTUAL_KEYBOARD) {
                let m = c.bind(registry, name, VIRTUAL_KEYBOARD, 1, Kind::Bound)?;
                let k = c.new_id(Kind::Keyboard);
                c.send(Writer::new(m, 0).uint(seat).uint(k))?;
                let fd = crate::conn::sealed_file(KEYMAP.as_bytes())?;
                let msg = Writer::new(k, 0)
                    .uint(1)
                    .uint(KEYMAP.len() as u32)
                    .finish()?;
                c.conn.queue_with_fd(msg, fd);
                c.keyboard = Some(k);
            }
            if let Some((name, _)) = wanted(&c, VIRTUAL_POINTER) {
                let m = c.bind(registry, name, VIRTUAL_POINTER, 1, Kind::Bound)?;
                let p = c.new_id(Kind::Pointer);
                c.send(Writer::new(m, 0).uint(seat).uint(p))?;
                c.pointer = Some(p);
            }
        }
        c.roundtrip()?;
        c.setup = false;
        Ok(c)
    }

    pub fn fd(&self) -> std::os::fd::RawFd {
        self.conn.fd()
    }

    /// Poll for writing too while this holds.
    pub fn wants_write(&self) -> bool {
        self.conn.wants_write()
    }

    /// The open windows, in the order they opened.
    pub fn windows(&self) -> Vec<Window> {
        self.slots
            .iter()
            .filter(|s| s.ready)
            .map(|s| s.shown.clone())
            .collect()
    }

    /// Every global the compositor offers: interface and version.
    pub fn globals(&self) -> Vec<(String, u32)> {
        self.globals
            .iter()
            .map(|g| (g.interface.clone(), g.version))
            .collect()
    }

    /// Whether the app can type and point into the session.
    pub fn can_type(&self) -> bool {
        self.keyboard.is_some()
    }

    pub fn can_point(&self) -> bool {
        self.pointer.is_some()
    }

    fn now(&self) -> u32 {
        self.epoch.elapsed().as_millis() as u32
    }

    /// Presses or releases a key by its Linux code, as the focused window
    /// sees it. Shift, Ctrl, Alt and Super carry over to the keys after.
    pub fn key(&mut self, code: u16, down: bool) -> Result<()> {
        let k = self.keyboard.ok_or(Error::Missing(VIRTUAL_KEYBOARD))?;
        let code = code as u32;
        let held = self.held.contains(&code);
        if down == held {
            return Ok(());
        }
        if down {
            self.held.push(code);
        } else {
            self.held.retain(|&h| h != code);
        }
        let t = self.now();
        self.send(Writer::new(k, 1).uint(t).uint(code).uint(down as u32))?;
        let mods = self.held.iter().fold(0, |m, &c| m | modifier_bit(c));
        if mods != self.mods {
            self.mods = mods;
            self.send(Writer::new(k, 2).uint(mods).uint(0).uint(0).uint(0))?;
        }
        Ok(())
    }

    /// Lets go of every key: the app went behind, or its page was covered.
    pub fn release_keys(&mut self) -> Result<()> {
        for code in self.held.clone() {
            self.key(code as u16, false)?;
        }
        Ok(())
    }

    /// Keys held down now, by code.
    pub fn held_keys(&self) -> &[u32] {
        &self.held
    }

    /// Moves the pointer by surface pixels.
    pub fn pointer_move(&mut self, dx: f64, dy: f64) -> Result<()> {
        let p = self.pointer.ok_or(Error::Missing(VIRTUAL_POINTER))?;
        let t = self.now();
        self.send(Writer::new(p, 0).uint(t).int(fixed(dx)).int(fixed(dy)))?;
        self.send(Writer::new(p, 4))
    }

    pub fn pointer_button(&mut self, button: u32, down: bool) -> Result<()> {
        let p = self.pointer.ok_or(Error::Missing(VIRTUAL_POINTER))?;
        let t = self.now();
        self.send(Writer::new(p, 2).uint(t).uint(button).uint(down as u32))?;
        self.send(Writer::new(p, 4))
    }

    /// Scrolls by wheel notches: positive is down, or right.
    pub fn pointer_scroll(&mut self, horizontal: bool, notches: i32) -> Result<()> {
        let p = self.pointer.ok_or(Error::Missing(VIRTUAL_POINTER))?;
        let t = self.now();
        let axis = horizontal as u32;
        // A wheel notch is 15 surface units, as libinput reports one.
        self.send(Writer::new(p, 5).uint(0))?;
        self.send(
            Writer::new(p, 7)
                .uint(t)
                .uint(axis)
                .int(fixed(15.0 * notches as f64))
                .int(notches),
        )?;
        self.send(Writer::new(p, 4))
    }

    /// Whether `watch_idle` can tell when the session is idle.
    pub fn can_watch_idle(&self) -> bool {
        self.idle_notifier.is_some()
    }

    /// Reports `Change::Idle(true)` once no input reached the session for
    /// `timeout_ms`, and `Idle(false)` when it comes again. A new timeout
    /// replaces the last.
    pub fn watch_idle(&mut self, timeout_ms: u32) -> Result<()> {
        let n = self.idle_notifier.ok_or(Error::Missing(IDLE))?;
        let seat = self.seat.ok_or(Error::Missing(SEAT))?;
        if let Some(old) = self.idle.take() {
            self.send(Writer::new(old, 0))?;
            self.objects.remove(&old);
        }
        let id = self.new_id(Kind::Idle);
        self.send(Writer::new(n, 1).uint(id).uint(timeout_ms).uint(seat))?;
        self.idle = Some(id);
        Ok(())
    }

    /// Whether the session can be locked.
    pub fn can_lock(&self) -> bool {
        self.lock_manager.is_some()
    }

    /// Whether our lock holds the session now.
    pub fn is_locked(&self) -> bool {
        self.lock.as_ref().is_some_and(|l| l.locked)
    }

    /// Locks the session: the outputs show black, and no app gets input,
    /// a plugged-in keyboard's included. `Change::Locked` confirms it.
    ///
    /// It makes no lock surfaces: the compositor covers each output in
    /// black itself, and labwc 0.8.3 crashed on unlock with ours in place.
    pub fn lock(&mut self) -> Result<()> {
        let manager = self.lock_manager.ok_or(Error::Missing(SESSION_LOCK))?;
        if self.lock.is_some() {
            return Ok(());
        }
        let id = self.new_id(Kind::Lock);
        self.send(Writer::new(manager, 1).uint(id))?;
        self.lock = Some(Lock { id, locked: false });
        Ok(())
    }

    /// Gives the session back, and its lock screens go.
    pub fn unlock(&mut self) -> Result<()> {
        let Some(l) = self.lock.take() else {
            return Ok(());
        };
        for id in self.lock_surfaces() {
            self.close_window(id)?;
        }
        // After `locked` only unlock_and_destroy may end it; before, destroy.
        self.send(Writer::new(l.id, if l.locked { 2 } else { 0 }))?;
        self.objects.remove(&l.id);
        Ok(())
    }

    /// Whether the display can be turned off and on.
    pub fn has_power(&self) -> bool {
        self.outputs.iter().any(|o| o.power.is_some())
    }

    /// Writes what waits, reading nothing. Never blocks.
    pub fn send_now(&mut self) -> Result<()> {
        self.conn.flush().map(|_| ())
    }

    /// Reads what came, writes what waits. Never blocks.
    pub fn dispatch(&mut self) -> Result<Vec<Change>> {
        self.conn.flush()?;
        self.conn.fill()?;
        let mut changes = Vec::new();
        while let Some(m) = self.conn.pop()? {
            if let Some(c) = self.handle(m)? {
                // One note that the list changed is enough; every key counts.
                if c != Change::Windows || !changes.contains(&c) {
                    changes.push(c);
                }
            }
        }
        self.conn.flush()?;
        Ok(changes)
    }

    /// Focuses a window, bringing it back if minimized.
    pub fn activate(&mut self, id: WindowId) -> Result<()> {
        let seat = self.seat.ok_or(Error::Missing(SEAT))?;
        if !self.is_window(id) {
            return Ok(());
        }
        self.send(Writer::new(id, 3))?;
        self.send(Writer::new(id, 4).uint(seat))
    }

    pub fn close(&mut self, id: WindowId) -> Result<()> {
        if self.is_window(id) {
            self.send(Writer::new(id, 5))?;
        }
        Ok(())
    }

    pub fn set_minimized(&mut self, id: WindowId, on: bool) -> Result<()> {
        if self.is_window(id) {
            self.send(Writer::new(id, if on { 2 } else { 3 }))?;
        }
        Ok(())
    }

    pub fn set_maximized(&mut self, id: WindowId, on: bool) -> Result<()> {
        if self.is_window(id) {
            self.send(Writer::new(id, if on { 0 } else { 1 }))?;
        }
        Ok(())
    }

    /// Turns every output off or on. A `Change::Power` confirms it.
    pub fn set_power(&mut self, on: bool) -> Result<()> {
        let powers: Vec<u32> = self.outputs.iter().filter_map(|o| o.power).collect();
        if powers.is_empty() {
            return Err(Error::Missing(POWER_MANAGER));
        }
        for p in powers {
            self.send(Writer::new(p, 0).uint(on as u32))?;
        }
        Ok(())
    }

    fn is_window(&self, id: WindowId) -> bool {
        self.objects.get(&id) == Some(&Kind::Handle)
    }

    fn new_id(&mut self, kind: Kind) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.objects.insert(id, kind);
        id
    }

    fn send(&mut self, w: Writer) -> Result<()> {
        let m = w.finish()?;
        self.conn.queue(m);
        Ok(())
    }

    fn bind(
        &mut self,
        registry: u32,
        name: u32,
        iface: &str,
        version: u32,
        kind: Kind,
    ) -> Result<u32> {
        let id = self.new_id(kind);
        self.send(
            Writer::new(registry, 0)
                .uint(name)
                .string(iface)
                .uint(version)
                .uint(id),
        )?;
        Ok(id)
    }

    fn add_output(&mut self, registry: u32, name: u32) -> Result<()> {
        let id = self.bind(registry, name, OUTPUT, 1, Kind::Output)?;
        let power = match self.power_manager {
            Some(pm) => {
                let p = self.new_id(Kind::Power);
                self.send(Writer::new(pm, 0).uint(p).uint(id))?;
                Some(p)
            }
            None => None,
        };
        self.outputs.push(Output {
            global: name,
            id,
            power,
        });
        Ok(())
    }

    /// Asks for a callback and waits for it, reading everything before it.
    /// Blocks up to a few seconds. A client about to hang up calls it first:
    /// libwayland drops a client on hang-up without reading what it sent.
    pub fn roundtrip(&mut self) -> Result<()> {
        let cb = self.new_id(Kind::Callback);
        self.send(Writer::new(DISPLAY, 0).uint(cb))?;
        let end = Instant::now() + CONNECT_TIMEOUT;
        loop {
            self.conn.flush()?;
            while let Some(m) = self.conn.pop()? {
                self.handle(m)?;
            }
            if let Some(i) = self.done_syncs.iter().position(|&d| d == cb) {
                self.done_syncs.remove(i);
                return Ok(());
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            let mut pfd = libc::pollfd {
                fd: self.conn.fd(),
                events: libc::POLLIN
                    | if self.conn.wants_write() {
                        libc::POLLOUT
                    } else {
                        0
                    },
                revents: 0,
            };
            // SAFETY: one pollfd we own.
            unsafe { libc::poll(&mut pfd, 1, left.as_millis() as i32) };
            self.conn.fill()?;
        }
    }

    fn slot(&mut self, id: u32) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|s| s.shown.id == id)
    }

    fn handle(&mut self, m: Message) -> Result<Option<Change>> {
        let mut a = Args::new(&m.body);
        if m.object == DISPLAY {
            return match m.opcode {
                0 => {
                    let object = a.uint()?;
                    let code = a.uint()?;
                    let message = a.string()?.unwrap_or_default();
                    Err(Error::Protocol {
                        object,
                        code,
                        message,
                    })
                }
                1 => {
                    let id = a.uint()?;
                    self.objects.remove(&id);
                    Ok(None)
                }
                _ => Ok(None),
            };
        }
        // Events for an object we no longer know crossed our destroy.
        let Some(&kind) = self.objects.get(&m.object) else {
            return Ok(None);
        };
        match (kind, m.opcode) {
            (Kind::Registry, 0) => {
                let name = a.uint()?;
                let interface = a
                    .string()?
                    .ok_or(Error::Invalid("global without an interface"))?;
                let version = a.uint()?;
                let output = interface == OUTPUT;
                self.globals.push(Global {
                    name,
                    interface,
                    version,
                });
                if output && !self.setup {
                    self.add_output(m.object, name)?;
                }
                Ok(None)
            }
            (Kind::Registry, 1) => {
                let name = a.uint()?;
                self.globals.retain(|g| g.name != name);
                if let Some(i) = self.outputs.iter().position(|o| o.global == name) {
                    let o = self.outputs.remove(i);
                    if let Some(p) = o.power {
                        self.send(Writer::new(p, 1))?;
                        self.objects.remove(&p);
                    }
                }
                Ok(None)
            }
            (Kind::Callback, 0) => {
                self.done_syncs.push(m.object);
                Ok(None)
            }
            (Kind::Manager, 0) => {
                let id = a.uint()?;
                if id < SERVER_IDS || self.objects.contains_key(&id) {
                    return Err(Error::Invalid("bad window handle id"));
                }
                if self.slots.len() >= MAX_WINDOWS {
                    return Err(Error::Invalid("too many windows"));
                }
                self.objects.insert(id, Kind::Handle);
                let w = Window {
                    id,
                    ..Window::default()
                };
                self.slots.push(Slot {
                    shown: w.clone(),
                    next: w,
                    ready: false,
                });
                Ok(None)
            }
            (Kind::Manager, 1) => {
                self.manager = None;
                Ok(None)
            }
            (Kind::Handle, 0 | 1) => {
                let text = cut(a.string()?.unwrap_or_default());
                if let Some(s) = self.slot(m.object) {
                    if m.opcode == 0 {
                        s.next.title = text;
                    } else {
                        s.next.app_id = text;
                    }
                }
                Ok(None)
            }
            (Kind::Handle, 4) => {
                let raw = a.array()?;
                let mut w = Window::default();
                for word in raw.chunks_exact(4) {
                    match u32::from_ne_bytes([word[0], word[1], word[2], word[3]]) {
                        0 => w.maximized = true,
                        1 => w.minimized = true,
                        2 => w.activated = true,
                        3 => w.fullscreen = true,
                        _ => {}
                    }
                }
                if let Some(s) = self.slot(m.object) {
                    s.next.maximized = w.maximized;
                    s.next.minimized = w.minimized;
                    s.next.activated = w.activated;
                    s.next.fullscreen = w.fullscreen;
                }
                Ok(None)
            }
            (Kind::Handle, 5) => {
                let Some(s) = self.slot(m.object) else {
                    return Ok(None);
                };
                let changed = !s.ready || s.shown != s.next;
                s.shown = s.next.clone();
                s.ready = true;
                Ok(changed.then_some(Change::Windows))
            }
            (Kind::Handle, 6) => {
                // The window is gone; the handle goes with it.
                self.send(Writer::new(m.object, 7))?;
                self.objects.remove(&m.object);
                let was_shown = self
                    .slots
                    .iter()
                    .position(|s| s.shown.id == m.object)
                    .map(|i| self.slots.remove(i).ready);
                Ok(was_shown.unwrap_or(false).then_some(Change::Windows))
            }
            (Kind::Lock, 0) => {
                if let Some(l) = self.lock.as_mut().filter(|l| l.id == m.object) {
                    l.locked = true;
                }
                Ok(Some(Change::Locked))
            }
            (Kind::Lock, 1) => {
                // Refused, or ended by the compositor: destroy, never unlock.
                if self.lock.as_ref().is_some_and(|l| l.id == m.object) {
                    self.lock = None;
                    self.send(Writer::new(m.object, 0))?;
                    self.objects.remove(&m.object);
                }
                Ok(Some(Change::LockFailed))
            }
            (
                Kind::WmBase
                | Kind::XdgSurface
                | Kind::Toplevel
                | Kind::Layer
                | Kind::LockSurface
                | Kind::Buffer
                | Kind::SeatKeyboard
                | Kind::SeatPointer
                | Kind::Seat,
                _,
            ) => self.window_event(kind, &m),
            (Kind::Idle, 0 | 1) if self.idle == Some(m.object) => {
                Ok(Some(Change::Idle(m.opcode == 0)))
            }
            (Kind::Power, 0) => {
                let mode = a.uint()?;
                Ok(Some(Change::Power { on: mode != 0 }))
            }
            (Kind::Power, 1) => {
                self.send(Writer::new(m.object, 1))?;
                self.objects.remove(&m.object);
                for o in &mut self.outputs {
                    if o.power == Some(m.object) {
                        o.power = None;
                    }
                }
                Ok(Some(Change::PowerFailed))
            }
            // Seats, outputs, and window events we don't use.
            _ => Ok(None),
        }
    }
}

/// wl_fixed: 24.8.
fn fixed(v: f64) -> i32 {
    (v * 256.0).round().clamp(i32::MIN as f64, i32::MAX as f64) as i32
}

fn cut(mut s: String) -> String {
    if s.len() > MAX_TEXT {
        let mut end = MAX_TEXT;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

mod window;
pub use window::{Keys, Layer, LayerSpec, Pointer, SurfaceId, anchor};

#[cfg(test)]
mod tests;
