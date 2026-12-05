//! Our own surfaces on the session, drawn from shared memory in two
//! buffers: xdg-shell toplevels of a fixed size (a device app's panel),
//! layer-shell surfaces (the bar, the app menu), and a clear catcher that
//! takes the clicks around the menu. With them come the keys the seat
//! sends while one has focus, and the pointer over them.

use super::{Change, Client, Kind};
use crate::wire::{Args, Message, Writer};
use crate::{Error, Result};
use std::os::fd::{AsRawFd, OwnedFd};

pub(super) const COMPOSITOR: &str = "wl_compositor";
pub(super) const SHM: &str = "wl_shm";
pub(super) const WM_BASE: &str = "xdg_wm_base";
pub(super) const DECORATION: &str = "zxdg_decoration_manager_v1";
pub(super) const LAYER_SHELL: &str = "zwlr_layer_shell_v1";
pub(super) const CURSOR_SHAPE: &str = "wp_cursor_shape_manager_v1";
pub(super) const VIEWPORTER: &str = "wp_viewporter";
pub(super) const SINGLE_PIXEL: &str = "wp_single_pixel_buffer_manager_v1";
/// zxdg_toplevel_decoration_v1's server_side mode.
const SERVER_SIDE: u32 = 2;
/// wp_cursor_shape_device_v1's default arrow.
const ARROW: u32 = 1;
/// wl_seat's pointer capability.
const HAS_POINTER: u32 = 1;
/// No surface of ours is bigger than a 4K screen.
const MAX_SIDE: u32 = 4096;

/// XRGB8888, which every compositor takes.
const XRGB8888: u32 = 1;

/// A surface of ours: its xdg_toplevel's id, or its layer surface's.
pub type SurfaceId = u32;

/// Which layer a layer surface sits in, above the windows or under them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Bottom = 1,
    Top = 2,
    Overlay = 3,
}

/// The edges a layer surface holds to.
pub mod anchor {
    pub const TOP: u32 = 1;
    pub const BOTTOM: u32 = 2;
    pub const LEFT: u32 = 4;
    pub const RIGHT: u32 = 8;
}

/// Whether a layer surface takes the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    None = 0,
    /// All keys while it is mapped.
    Exclusive = 1,
    /// Keys once clicked, as a window.
    OnDemand = 2,
}

/// A layer surface to open. A side of 0 stretches between the anchors.
#[derive(Debug, Clone, Copy)]
pub struct LayerSpec<'a> {
    pub namespace: &'a str,
    pub layer: Layer,
    pub anchor: u32,
    pub width: u32,
    pub height: u32,
    /// Room kept clear for it at its edge; 0 none, -1 under everything.
    pub exclusive: i32,
    /// Top, right, bottom, left.
    pub margin: [i32; 4],
    pub keys: Keys,
}

/// The pointer over a surface of ours, in its own pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointer {
    Enter {
        x: f64,
        y: f64,
    },
    Leave,
    Motion {
        x: f64,
        y: f64,
    },
    /// A Linux button code: 272 left, 273 right, 274 middle.
    Button {
        button: u32,
        down: bool,
    },
    /// Down is positive, in surface pixels.
    Scroll(f64),
}

pub(super) struct Shell {
    pub compositor: u32,
    pub shm: u32,
    pub wm_base: u32,
    /// Title bars drawn by the compositor, as for every other window.
    pub decoration: Option<u32>,
    pub layer_shell: Option<u32>,
    pub cursor_shape: Option<u32>,
    pub viewporter: Option<u32>,
    pub single_pixel: Option<u32>,
}

enum Role {
    Toplevel {
        xdg_surface: u32,
        decoration: Option<u32>,
    },
    Layer,
    /// Clear, from one transparent pixel stretched over the screen.
    Catcher {
        viewport: u32,
        pixel: u32,
    },
    /// What the screen shows while the session is locked.
    Lock,
}

pub(super) struct Win {
    pub id: SurfaceId,
    role: Role,
    pub surface: u32,
    bufs: Option<Bufs>,
    pub w: u32,
    pub h: u32,
    /// Acked its first configure: it may be drawn.
    pub ready: bool,
    /// A size the compositor gave a toplevel, until its configure ends.
    pending: Option<(u32, u32)>,
}

/// Two frames in one shared file, made once the size is known.
struct Bufs {
    pool: u32,
    buffers: [u32; 2],
    busy: [bool; 2],
    /// Which buffer the next frame goes into.
    next: usize,
    map: Map,
}

/// Both buffers, mapped in one shared file.
struct Map {
    ptr: *mut u32,
    len_px: usize,
    _fd: OwnedFd,
}

impl Map {
    fn new(fd: OwnedFd, len_px: usize) -> Result<Map> {
        // SAFETY: mapping a file we sized to len_px * 4 bytes, shared, for
        // our own reads and writes; unmapped in Drop.
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len_px * 4,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Map {
            ptr: ptr.cast(),
            len_px,
            _fd: fd,
        })
    }

    fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: the mapping holds len_px u32s and lives as long as self.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len_px) }
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: unmapping what new mapped, once.
        unsafe { libc::munmap(self.ptr.cast(), self.len_px * 4) };
    }
}

/// A shared-memory file of `bytes`, zeroed.
fn shm_file(bytes: usize) -> std::io::Result<OwnedFd> {
    let fd = crate::conn::sealed_file(&[])?;
    // SAFETY: ftruncate on a file we own.
    if unsafe { libc::ftruncate(fd.as_raw_fd(), bytes as libc::off_t) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(fd)
}

fn fixed_to_f64(v: i32) -> f64 {
    v as f64 / 256.0
}

impl Client {
    /// Whether the session lets us make windows.
    pub fn can_make_windows(&self) -> bool {
        self.shell.is_some()
    }

    /// Whether the session takes layer surfaces: a bar, a menu.
    pub fn can_make_layers(&self) -> bool {
        self.shell.as_ref().is_some_and(|s| s.layer_shell.is_some())
    }

    /// Whether `open_catcher` can make its clear surface.
    pub fn can_catch(&self) -> bool {
        self.shell.as_ref().is_some_and(|s| {
            s.layer_shell.is_some() && s.viewporter.is_some() && s.single_pixel.is_some()
        })
    }

    fn shell(&self) -> Result<&Shell> {
        self.shell.as_ref().ok_or(Error::Missing(WM_BASE))
    }

    /// Opens a window of `w` by `h` pixels, never smaller than `min`. It
    /// may be drawn once `Change::WindowReady` says so, and says so again
    /// at each new size the compositor gives: draw the whole frame then.
    pub fn open_window(
        &mut self,
        title: &str,
        app_id: &str,
        (w, h): (u32, u32),
        min: (u32, u32),
    ) -> Result<SurfaceId> {
        let sh = self.shell()?;
        let (compositor, wm_base, deco) = (sh.compositor, sh.wm_base, sh.decoration);
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
            return Err(Error::Invalid("window size"));
        }
        self.ensure_keyboard()?;
        let surface = self.new_id(Kind::Plain);
        self.send(Writer::new(compositor, 0).uint(surface))?;
        let xdg_surface = self.new_id(Kind::XdgSurface);
        self.send(Writer::new(wm_base, 2).uint(xdg_surface).uint(surface))?;
        let toplevel = self.new_id(Kind::Toplevel);
        self.send(Writer::new(xdg_surface, 1).uint(toplevel))?;
        // Before the first commit, as the protocol asks.
        let decoration = match deco {
            Some(m) => {
                let d = self.new_id(Kind::Plain);
                self.send(Writer::new(m, 1).uint(d).uint(toplevel))?;
                self.send(Writer::new(d, 1).uint(SERVER_SIDE))?;
                Some(d)
            }
            None => None,
        };
        self.send(Writer::new(toplevel, 2).string(title))?;
        self.send(Writer::new(toplevel, 3).string(app_id))?;
        // No largest size; the smallest holds the picture once.
        self.send(Writer::new(toplevel, 7).int(0).int(0))?;
        self.send(Writer::new(toplevel, 8).int(min.0 as i32).int(min.1 as i32))?;
        self.send(Writer::new(surface, 6))?;
        let bufs = self.make_bufs(w, h)?;
        self.windows_ours.push(Win {
            id: toplevel,
            role: Role::Toplevel {
                xdg_surface,
                decoration,
            },
            surface,
            bufs: Some(bufs),
            w,
            h,
            ready: false,
            pending: None,
        });
        Ok(toplevel)
    }

    /// Opens a layer surface. Its buffers come with its first configure,
    /// at the size the compositor gives; `Change::WindowReady` says so, and
    /// says again if the size changes.
    pub fn open_layer(&mut self, spec: &LayerSpec) -> Result<SurfaceId> {
        let sh = self.shell()?;
        let compositor = sh.compositor;
        let ls = sh.layer_shell.ok_or(Error::Missing(LAYER_SHELL))?;
        if spec.width > MAX_SIDE || spec.height > MAX_SIDE {
            return Err(Error::Invalid("layer size"));
        }
        self.ensure_keyboard()?;
        let surface = self.new_id(Kind::Plain);
        self.send(Writer::new(compositor, 0).uint(surface))?;
        let layer = self.layer_surface(ls, surface, spec)?;
        self.send(Writer::new(surface, 6))?;
        self.windows_ours.push(Win {
            id: layer,
            role: Role::Layer,
            surface,
            bufs: None,
            w: spec.width,
            h: spec.height,
            ready: false,
            pending: None,
        });
        Ok(layer)
    }

    /// A clear surface over the whole screen, in the overlay layer, that
    /// takes every click not on a surface opened after it: the way to hear
    /// a click outside a menu.
    pub fn open_catcher(&mut self, namespace: &str) -> Result<SurfaceId> {
        self.open_clear(&LayerSpec {
            namespace,
            layer: Layer::Overlay,
            anchor: anchor::TOP | anchor::BOTTOM | anchor::LEFT | anchor::RIGHT,
            width: 0,
            height: 0,
            exclusive: -1,
            margin: [0; 4],
            keys: Keys::None,
        })
    }

    /// A clear layer surface that hears the pointer: one transparent pixel
    /// stretched over it, so it costs no buffer of ours.
    pub fn open_clear(&mut self, spec: &LayerSpec) -> Result<SurfaceId> {
        let sh = self.shell()?;
        let compositor = sh.compositor;
        let ls = sh.layer_shell.ok_or(Error::Missing(LAYER_SHELL))?;
        let vp = sh.viewporter.ok_or(Error::Missing(VIEWPORTER))?;
        let sp = sh.single_pixel.ok_or(Error::Missing(SINGLE_PIXEL))?;
        let surface = self.new_id(Kind::Plain);
        self.send(Writer::new(compositor, 0).uint(surface))?;
        let layer = self.layer_surface(ls, surface, spec)?;
        let viewport = self.new_id(Kind::Plain);
        self.send(Writer::new(vp, 1).uint(viewport).uint(surface))?;
        let pixel = self.new_id(Kind::Plain);
        self.send(
            Writer::new(sp, 1)
                .uint(pixel)
                .uint(0)
                .uint(0)
                .uint(0)
                .uint(0),
        )?;
        self.send(Writer::new(surface, 6))?;
        self.windows_ours.push(Win {
            id: layer,
            role: Role::Catcher { viewport, pixel },
            surface,
            bufs: None,
            w: spec.width,
            h: spec.height,
            ready: false,
            pending: None,
        });
        Ok(layer)
    }

    /// Asks for a new size for a layer surface. Its configure brings the
    /// new buffers, and `Change::WindowReady` says so.
    pub fn resize_layer(&mut self, id: SurfaceId, w: u32, h: u32) -> Result<()> {
        if w > MAX_SIDE || h > MAX_SIDE {
            return Err(Error::Invalid("layer size"));
        }
        let Some(win) = self
            .windows_ours
            .iter_mut()
            .find(|x| x.id == id && matches!(x.role, Role::Layer))
        else {
            return Ok(());
        };
        let surface = win.surface;
        self.send(Writer::new(id, 0).uint(w).uint(h))?;
        self.send(Writer::new(surface, 6))
    }

    /// A lock screen on each output, while our lock holds: the only
    /// surfaces shown, and the keyboard theirs. Each gets its buffers at
    /// its configure, and `Change::WindowReady` says so.
    pub fn lock_screens(&mut self) -> Result<Vec<SurfaceId>> {
        let Some(lock) = self.lock.as_ref().map(|l| l.id) else {
            return Ok(Vec::new());
        };
        let compositor = self.shell()?.compositor;
        self.ensure_keyboard()?;
        let outputs: Vec<u32> = self.outputs.iter().map(|o| o.id).collect();
        let mut out = Vec::new();
        for output in outputs {
            let surface = self.new_id(Kind::Plain);
            self.send(Writer::new(compositor, 0).uint(surface))?;
            let id = self.new_id(Kind::LockSurface);
            self.send(Writer::new(lock, 1).uint(id).uint(surface).uint(output))?;
            self.windows_ours.push(Win {
                id,
                role: Role::Lock,
                surface,
                bufs: None,
                w: 0,
                h: 0,
                ready: false,
                pending: None,
            });
            out.push(id);
        }
        Ok(out)
    }

    /// The lock screens made since the lock.
    pub fn lock_surfaces(&self) -> Vec<SurfaceId> {
        self.windows_ours
            .iter()
            .filter(|w| matches!(w.role, Role::Lock))
            .map(|w| w.id)
            .collect()
    }

    /// Moves a layer surface to another layer: a bar over a window that
    /// fills the screen, and back.
    pub fn set_layer(&mut self, id: SurfaceId, layer: Layer) -> Result<()> {
        let Some(w) = self.windows_ours.iter().find(|w| w.id == id) else {
            return Ok(());
        };
        if matches!(w.role, Role::Toplevel { .. }) {
            return Ok(());
        }
        let surface = w.surface;
        self.send(Writer::new(id, 8).uint(layer as u32))?;
        self.send(Writer::new(surface, 6))
    }

    fn layer_surface(&mut self, ls: u32, surface: u32, spec: &LayerSpec) -> Result<u32> {
        let layer = self.new_id(Kind::Layer);
        // No output: the compositor picks the one in use.
        self.send(
            Writer::new(ls, 0)
                .uint(layer)
                .uint(surface)
                .uint(0)
                .uint(spec.layer as u32)
                .string(spec.namespace),
        )?;
        self.send(Writer::new(layer, 0).uint(spec.width).uint(spec.height))?;
        self.send(Writer::new(layer, 1).uint(spec.anchor))?;
        self.send(Writer::new(layer, 2).int(spec.exclusive))?;
        let [t, r, b, l] = spec.margin;
        self.send(Writer::new(layer, 3).int(t).int(r).int(b).int(l))?;
        self.send(Writer::new(layer, 4).uint(spec.keys as u32))?;
        Ok(layer)
    }

    /// A pool of two frames of `w` by `h`.
    fn make_bufs(&mut self, w: u32, h: u32) -> Result<Bufs> {
        let shm = self.shell()?.shm;
        let frame = (w * h) as usize;
        let fd = shm_file(frame * 4 * 2)?;
        let theirs = fd.try_clone()?;
        let map = Map::new(fd, frame * 2)?;
        let pool = self.new_id(Kind::Plain);
        let msg = Writer::new(shm, 0)
            .uint(pool)
            .int((frame * 4 * 2) as i32)
            .finish()?;
        self.conn.queue_with_fd(msg, theirs);
        let mut buffers = [0; 2];
        for (i, b) in buffers.iter_mut().enumerate() {
            *b = self.new_id(Kind::Buffer);
            self.send(
                Writer::new(pool, 0)
                    .uint(*b)
                    .int((i * frame * 4) as i32)
                    .int(w as i32)
                    .int(h as i32)
                    .int((w * 4) as i32)
                    .uint(XRGB8888),
            )?;
        }
        Ok(Bufs {
            pool,
            buffers,
            busy: [false; 2],
            next: 0,
            map,
        })
    }

    fn drop_bufs(&mut self, b: Bufs) -> Result<()> {
        for obj in b.buffers {
            self.send(Writer::new(obj, 0))?;
            self.objects.remove(&obj);
        }
        self.send(Writer::new(b.pool, 1))?;
        self.objects.remove(&b.pool);
        Ok(())
    }

    /// The size a surface of ours has now.
    pub fn surface_size(&self, id: SurfaceId) -> Option<(u32, u32)> {
        self.windows_ours
            .iter()
            .find(|w| w.id == id && w.ready)
            .map(|w| (w.w, w.h))
    }

    /// The pixels of the surface's next frame, XRGB8888, row by row, or
    /// None while it isn't ready or both buffers are with the compositor.
    /// Draw the whole frame: the buffer holds an older one.
    pub fn window_frame(&mut self, id: SurfaceId) -> Option<&mut [u32]> {
        let w = self.windows_ours.iter_mut().find(|w| w.id == id)?;
        let frame = (w.w * w.h) as usize;
        let b = w.bufs.as_mut()?;
        if !w.ready || b.busy[b.next] {
            return None;
        }
        let start = b.next * frame;
        Some(&mut b.map.pixels()[start..start + frame])
    }

    /// Shows the frame drawn since `window_frame`; `rows` is what changed.
    pub fn present(&mut self, id: SurfaceId, rows: std::ops::Range<u32>) -> Result<()> {
        let Some(w) = self.windows_ours.iter_mut().find(|w| w.id == id) else {
            return Ok(());
        };
        let (surface, width, height, ready) = (w.surface, w.w, w.h, w.ready);
        let Some(b) = w.bufs.as_mut() else {
            return Ok(());
        };
        if !ready || b.busy[b.next] {
            return Ok(());
        }
        let buffer = b.buffers[b.next];
        let y0 = rows.start.min(height);
        let y1 = rows.end.clamp(y0, height);
        b.busy[b.next] = true;
        b.next ^= 1;
        self.send(Writer::new(surface, 1).uint(buffer).int(0).int(0))?;
        self.send(
            Writer::new(surface, 9)
                .int(0)
                .int(y0 as i32)
                .int(width as i32)
                .int((y1 - y0) as i32),
        )?;
        self.send(Writer::new(surface, 6))
    }

    /// Closes a surface of ours.
    pub fn close_window(&mut self, id: SurfaceId) -> Result<()> {
        let Some(i) = self.windows_ours.iter().position(|w| w.id == id) else {
            return Ok(());
        };
        let mut w = self.windows_ours.remove(i);
        if self.pointer_on == Some(id) {
            self.pointer_on = None;
        }
        match w.role {
            Role::Toplevel {
                xdg_surface,
                decoration,
            } => {
                if let Some(d) = decoration {
                    self.send(Writer::new(d, 0))?;
                    self.objects.remove(&d);
                }
                for obj in [w.id, xdg_surface] {
                    self.send(Writer::new(obj, 0))?;
                    self.objects.remove(&obj);
                }
            }
            Role::Layer => {
                self.send(Writer::new(w.id, 7))?;
                self.objects.remove(&w.id);
            }
            Role::Lock => {
                self.send(Writer::new(w.id, 0))?;
                self.objects.remove(&w.id);
            }
            Role::Catcher { viewport, pixel } => {
                for obj in [viewport, pixel] {
                    self.send(Writer::new(obj, 0))?;
                    self.objects.remove(&obj);
                }
                self.send(Writer::new(w.id, 7))?;
                self.objects.remove(&w.id);
            }
        }
        if let Some(b) = w.bufs.take() {
            self.drop_bufs(b)?;
        }
        self.send(Writer::new(w.surface, 0))?;
        self.objects.remove(&w.surface);
        Ok(())
    }

    /// The seat's keyboard, for keys into our surfaces. Bound once.
    fn ensure_keyboard(&mut self) -> Result<()> {
        if self.seat_keyboard.is_some() {
            return Ok(());
        }
        let seat = self.seat.ok_or(Error::Missing(super::SEAT))?;
        let k = self.new_id(Kind::SeatKeyboard);
        self.send(Writer::new(seat, 1).uint(k))?;
        self.seat_keyboard = Some(k);
        Ok(())
    }

    fn window_of_surface(&self, surface: u32) -> Option<SurfaceId> {
        self.windows_ours
            .iter()
            .find(|w| w.surface == surface)
            .map(|w| w.id)
    }

    /// The seat now has a pointer: hear it over our surfaces, with the
    /// arrow cursor there.
    fn ensure_pointer(&mut self) -> Result<()> {
        let (Some(seat), None, true) = (self.seat, self.seat_pointer, self.shell.is_some()) else {
            return Ok(());
        };
        let p = self.new_id(Kind::SeatPointer);
        self.send(Writer::new(seat, 0).uint(p))?;
        self.seat_pointer = Some(p);
        if let Some(m) = self.shell.as_ref().and_then(|s| s.cursor_shape) {
            let d = self.new_id(Kind::Plain);
            self.send(Writer::new(m, 1).uint(d).uint(p))?;
            self.cursor = Some(d);
        }
        Ok(())
    }

    /// A layer surface's configure: ack it, and make buffers of the size
    /// given when it is new or changed.
    fn configure_layer(
        &mut self,
        layer: u32,
        serial: u32,
        w: u32,
        h: u32,
    ) -> Result<Option<Change>> {
        let Some(i) = self.windows_ours.iter().position(|x| x.id == layer) else {
            return Ok(None);
        };
        // A lock surface acks with its request 1, a layer surface its 6.
        let ack = if matches!(self.windows_ours[i].role, Role::Lock) {
            1
        } else {
            6
        };
        self.send(Writer::new(layer, ack).uint(serial))?;
        let win = &self.windows_ours[i];
        let w = if w == 0 { win.w } else { w };
        let h = if h == 0 { win.h } else { h };
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
            return Err(Error::Invalid("layer configure size"));
        }
        let same = win.ready && win.w == w && win.h == h;
        if let Role::Catcher { viewport, pixel } = win.role {
            let surface = win.surface;
            self.send(Writer::new(surface, 1).uint(pixel).int(0).int(0))?;
            self.send(Writer::new(viewport, 2).int(w as i32).int(h as i32))?;
            self.send(Writer::new(surface, 6))?;
            let win = &mut self.windows_ours[i];
            (win.w, win.h, win.ready) = (w, h, true);
            return Ok(None);
        }
        if same {
            return Ok(None);
        }
        let old = self.windows_ours[i].bufs.take();
        if let Some(b) = old {
            self.drop_bufs(b)?;
        }
        let bufs = self.make_bufs(w, h)?;
        let win = &mut self.windows_ours[i];
        (win.w, win.h, win.ready, win.bufs) = (w, h, true, Some(bufs));
        Ok(Some(Change::WindowReady(layer)))
    }

    /// Events for our surfaces, their keyboard and their pointer.
    pub(super) fn window_event(&mut self, kind: Kind, m: &Message) -> Result<Option<Change>> {
        let mut a = Args::new(&m.body);
        match (kind, m.opcode) {
            (Kind::WmBase, 0) => {
                let serial = a.uint()?;
                let wm = m.object;
                self.send(Writer::new(wm, 3).uint(serial))?;
                Ok(None)
            }
            (Kind::XdgSurface, 0) => {
                let serial = a.uint()?;
                self.send(Writer::new(m.object, 4).uint(serial))?;
                let Some(i) = self.windows_ours.iter().position(|w| {
                    matches!(w.role, Role::Toplevel { xdg_surface, .. } if xdg_surface == m.object)
                }) else {
                    return Ok(None);
                };
                let win = &mut self.windows_ours[i];
                let first = !win.ready;
                win.ready = true;
                let id = win.id;
                let resized = match win.pending.take() {
                    Some((w, h)) if (w, h) != (win.w, win.h) => {
                        let old = win.bufs.take();
                        if let Some(b) = old {
                            self.drop_bufs(b)?;
                        }
                        let bufs = self.make_bufs(w, h)?;
                        let win = &mut self.windows_ours[i];
                        (win.w, win.h, win.bufs) = (w, h, Some(bufs));
                        true
                    }
                    _ => false,
                };
                Ok((first || resized).then_some(Change::WindowReady(id)))
            }
            (Kind::Toplevel, 0) => {
                let w = a.int()?;
                let h = a.int()?;
                // Zero: ours to pick, and we keep what we have.
                if w > 0 && h > 0 {
                    let (w, h) = ((w as u32).min(MAX_SIDE), (h as u32).min(MAX_SIDE));
                    if let Some(win) = self.windows_ours.iter_mut().find(|x| x.id == m.object) {
                        win.pending = Some((w, h));
                    }
                }
                Ok(None)
            }
            (Kind::Toplevel, 1) => Ok(Some(Change::WindowClosed(m.object))),
            (Kind::Layer, 0) => {
                let serial = a.uint()?;
                let w = a.uint()?;
                let h = a.uint()?;
                self.configure_layer(m.object, serial, w, h)
            }
            (Kind::Layer, 1) => Ok(Some(Change::WindowClosed(m.object))),
            (Kind::LockSurface, 0) => {
                let serial = a.uint()?;
                let w = a.uint()?;
                let h = a.uint()?;
                self.configure_layer(m.object, serial, w, h)
            }
            (Kind::Buffer, 0) => {
                for w in &mut self.windows_ours {
                    let Some(b) = w.bufs.as_mut() else {
                        continue;
                    };
                    if let Some(i) = b.buffers.iter().position(|&x| x == m.object) {
                        b.busy[i] = false;
                        return Ok(Some(Change::WindowFree(w.id)));
                    }
                }
                Ok(None)
            }
            (Kind::SeatKeyboard, 1) => {
                a.uint()?;
                let surface = a.uint()?;
                Ok(self
                    .window_of_surface(surface)
                    .map(|w| Change::WindowFocus(w, true)))
            }
            (Kind::SeatKeyboard, 2) => {
                a.uint()?;
                let surface = a.uint()?;
                Ok(self
                    .window_of_surface(surface)
                    .map(|w| Change::WindowFocus(w, false)))
            }
            (Kind::SeatKeyboard, 3) => {
                a.uint()?;
                a.uint()?;
                let code = a.uint()?;
                let down = a.uint()? == 1;
                // Keys go to the surface with focus; enter told us which.
                Ok(Some(Change::WindowKey(
                    code.min(u16::MAX as u32) as u16,
                    down,
                )))
            }
            (Kind::Seat, 0) => {
                if a.uint()? & HAS_POINTER != 0 {
                    self.ensure_pointer()?;
                }
                Ok(None)
            }
            (Kind::SeatPointer, 0) => {
                let serial = a.uint()?;
                let surface = a.uint()?;
                let x = fixed_to_f64(a.int()?);
                let y = fixed_to_f64(a.int()?);
                let Some(id) = self.window_of_surface(surface) else {
                    self.pointer_on = None;
                    return Ok(None);
                };
                self.pointer_on = Some(id);
                if let Some(d) = self.cursor {
                    self.send(Writer::new(d, 1).uint(serial).uint(ARROW))?;
                }
                Ok(Some(Change::Pointer(id, Pointer::Enter { x, y })))
            }
            (Kind::SeatPointer, 1) => {
                a.uint()?;
                let surface = a.uint()?;
                let id = self.window_of_surface(surface);
                if id.is_some() && id == self.pointer_on {
                    self.pointer_on = None;
                }
                Ok(id.map(|id| Change::Pointer(id, Pointer::Leave)))
            }
            (Kind::SeatPointer, 2) => {
                a.uint()?;
                let x = fixed_to_f64(a.int()?);
                let y = fixed_to_f64(a.int()?);
                Ok(self
                    .pointer_on
                    .map(|id| Change::Pointer(id, Pointer::Motion { x, y })))
            }
            (Kind::SeatPointer, 3) => {
                a.uint()?;
                a.uint()?;
                let button = a.uint()?;
                let down = a.uint()? == 1;
                Ok(self
                    .pointer_on
                    .map(|id| Change::Pointer(id, Pointer::Button { button, down })))
            }
            (Kind::SeatPointer, 4) => {
                a.uint()?;
                let axis = a.uint()?;
                let v = fixed_to_f64(a.int()?);
                Ok(self
                    .pointer_on
                    .filter(|_| axis == 0)
                    .map(|id| Change::Pointer(id, Pointer::Scroll(v))))
            }
            _ => Ok(None),
        }
    }
}
