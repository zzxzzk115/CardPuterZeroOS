//! Mutation fuzzing: real compositor events, bytes flipped, cut, grown and
//! sizes forged. The client must never panic and never grow without bound;
//! an error is fine. Deterministic, so a failure reproduces.

use gh0st_wayland::wire::{self, Args, Writer};
use gh0st_wayland::{Client, Conn};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

// The ids a client makes while connecting, in order: the registry, a
// callback, the manager, the seat, the power manager, the output and its
// power, the second callback.
const REGISTRY: u32 = 2;
const MANAGER: u32 = 4;
const POWER: u32 = 8;
const H1: u32 = 0xff00_0001;
const H2: u32 = 0xff00_0002;

fn msg(w: Writer) -> Vec<u8> {
    w.finish().expect("message")
}

/// The server's side of connecting: globals before the first sync's
/// answer, then an answer to the second.
fn serve(mut b: UnixStream) -> UnixStream {
    let mut buf = Vec::new();
    let mut syncs = 0;
    while syncs < 2 {
        let m = loop {
            if let Some((m, n)) = wire::split(&buf).expect("split") {
                buf.drain(..n);
                break m;
            }
            let mut chunk = [0u8; 4096];
            let n = b.read(&mut chunk).expect("read");
            assert!(n > 0, "client hung up");
            buf.extend_from_slice(&chunk[..n]);
        };
        if (m.object, m.opcode) != (1, 0) {
            continue;
        }
        let cb = Args::new(&m.body).uint().expect("callback id");
        if syncs == 0 {
            for (name, iface, v) in [
                (1, "wl_seat", 7),
                (2, "zwlr_foreign_toplevel_manager_v1", 3),
                (3, "wl_output", 4),
                (4, "zwlr_output_power_manager_v1", 1),
            ] {
                b.write_all(&msg(Writer::new(REGISTRY, 0)
                    .uint(name)
                    .string(iface)
                    .uint(v)))
                    .expect("global");
            }
        }
        b.write_all(&msg(Writer::new(cb, 0).uint(0))).expect("done");
        b.write_all(&msg(Writer::new(1, 1).uint(cb)))
            .expect("delete_id");
        syncs += 1;
    }
    b
}

fn corpus() -> Vec<Vec<u8>> {
    let states: Vec<u8> = [0u32, 2, 3, 9]
        .iter()
        .flat_map(|s| s.to_ne_bytes())
        .collect();
    vec![
        msg(Writer::new(MANAGER, 0).uint(H1)),
        msg(Writer::new(H1, 0).string("A title with ünïcode")),
        msg(Writer::new(H1, 1).string("org.example.App")),
        msg(Writer::new(H1, 4).array(&states)),
        msg(Writer::new(H1, 5)),
        msg(Writer::new(H1, 2).uint(7)),
        msg(Writer::new(H1, 7).uint(0)),
        msg(Writer::new(H1, 6)),
        msg(Writer::new(MANAGER, 0).uint(H2)),
        msg(Writer::new(H2, 0).string(&"x".repeat(600))),
        msg(Writer::new(H2, 5)),
        msg(Writer::new(MANAGER, 1)),
        msg(Writer::new(POWER, 0).uint(0)),
        msg(Writer::new(POWER, 1)),
        msg(Writer::new(REGISTRY, 0).uint(9).string("wl_output").uint(4)),
        msg(Writer::new(REGISTRY, 1).uint(3)),
        msg(Writer::new(1, 1).uint(5)),
        msg(Writer::new(1, 0).uint(4).uint(1).string("oops")),
    ]
}

fn mutate(r: &mut Rng, m: &mut Vec<u8>) {
    if m.is_empty() {
        return;
    }
    match r.below(6) {
        0 => {
            let i = r.below(m.len());
            m[i] ^= 1 << r.below(8);
        }
        1 => {
            let i = r.below(m.len());
            m[i] = r.next() as u8;
        }
        2 => m.truncate(r.below(m.len() + 1)),
        3 => {
            for _ in 0..r.below(64) {
                m.push(r.next() as u8);
            }
        }
        4 if m.len() >= 8 => {
            // Forge the size, keeping the opcode.
            let size = (r.below(0x1_0000) as u32) << 16;
            let word = u32::from_ne_bytes([m[4], m[5], m[6], m[7]]) & 0xffff | size;
            m[4..8].copy_from_slice(&word.to_ne_bytes());
        }
        _ if m.len() >= 12 => {
            // A huge length where a string or array would start.
            m[8..12].copy_from_slice(&u32::MAX.to_ne_bytes());
        }
        _ => {}
    }
}

fn client() -> (Client, UnixStream) {
    let (a, b) = UnixStream::pair().expect("pair");
    let server = std::thread::spawn(move || serve(b));
    let c = Client::start(Conn::from_fd(a.into()).expect("conn")).expect("start");
    (c, server.join().expect("server"))
}

#[test]
fn the_setup_alone_connects() {
    let (c, _b) = client();
    assert!(c.has_power());
    assert!(c.windows().is_empty());
}

#[test]
fn mutated_events_never_panic() {
    let corpus = corpus();
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..600 {
        let (mut c, mut b) = client();
        b.set_nonblocking(true).expect("nonblocking");
        for _ in 0..8 {
            let mut m = corpus[r.below(corpus.len())].clone();
            for _ in 0..r.below(3) {
                mutate(&mut r, &mut m);
            }
            if b.write_all(&m).is_err() {
                break;
            }
            match c.dispatch() {
                Ok(_) => {
                    assert!(c.windows().len() <= 16);
                    for w in c.windows() {
                        assert!(w.title.len() <= 256 && w.app_id.len() <= 256);
                    }
                }
                Err(_) => break,
            }
        }
    }
}

#[test]
fn unmutated_events_keep_the_model_right() {
    let (mut c, mut b) = client();
    for m in corpus().iter().take(5) {
        b.write_all(m).expect("write");
    }
    c.dispatch().expect("dispatch");
    let w = c.windows();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].title, "A title with ünïcode");
    assert!(w[0].maximized && w[0].activated && w[0].fullscreen && !w[0].minimized);
}

/// The setup again, with what windows, layers and the pointer need.
fn serve_layers(mut b: UnixStream) -> UnixStream {
    let mut buf = Vec::new();
    let mut syncs = 0;
    while syncs < 2 {
        let m = next(&mut b, &mut buf);
        if (m.object, m.opcode) != (1, 0) {
            continue;
        }
        let cb = Args::new(&m.body).uint().expect("callback id");
        if syncs == 0 {
            for (name, iface, v) in [
                (1, "wl_seat", 7),
                (2, "zwlr_foreign_toplevel_manager_v1", 3),
                (3, "wl_compositor", 6),
                (4, "wl_shm", 1),
                (5, "xdg_wm_base", 5),
                (6, "zwlr_layer_shell_v1", 4),
                (7, "wp_cursor_shape_manager_v1", 1),
                (8, "wp_viewporter", 1),
                (9, "wp_single_pixel_buffer_manager_v1", 1),
            ] {
                b.write_all(&msg(Writer::new(REGISTRY, 0)
                    .uint(name)
                    .string(iface)
                    .uint(v)))
                    .expect("global");
            }
        }
        b.write_all(&msg(Writer::new(cb, 0).uint(0))).expect("done");
        b.write_all(&msg(Writer::new(1, 1).uint(cb)))
            .expect("delete_id");
        syncs += 1;
    }
    b
}

fn next(b: &mut UnixStream, buf: &mut Vec<u8>) -> wire::Message {
    loop {
        if let Some((m, n)) = wire::split(buf).expect("split") {
            buf.drain(..n);
            return m;
        }
        let mut chunk = [0u8; 4096];
        let n = b.read(&mut chunk).expect("read");
        assert!(n > 0, "client hung up");
        buf.extend_from_slice(&chunk[..n]);
    }
}

/// A client with a bar open and the seat's pointer bound, and the ids the
/// events go to: the seat, the pointer, the keyboard, the layer surface
/// and its wl_surface.
fn layered() -> (Client, UnixStream, [u32; 5]) {
    let (a, b) = UnixStream::pair().expect("pair");
    let server = std::thread::spawn(move || serve_layers(b));
    let mut c = Client::start(Conn::from_fd(a.into()).expect("conn")).expect("start");
    let mut b = server.join().expect("server");
    let mut buf = Vec::new();
    let seat = 5;
    b.write_all(&msg(Writer::new(seat, 0).uint(3)))
        .expect("caps");
    let spec = gh0st_wayland::LayerSpec {
        namespace: "bar",
        layer: gh0st_wayland::Layer::Top,
        anchor: gh0st_wayland::anchor::TOP,
        width: 0,
        height: 32,
        exclusive: 32,
        margin: [0; 4],
        keys: gh0st_wayland::Keys::None,
    };
    let layer = c.open_layer(&spec).expect("layer");
    c.dispatch().expect("dispatch");
    // wl_compositor.create_surface comes right before the layer surface.
    let surface = layer - 1;
    let (mut pointer, mut keyboard) = (0, 0);
    while pointer == 0 || keyboard == 0 {
        let m = next(&mut b, &mut buf);
        let first = Args::new(&m.body).uint().unwrap_or(0);
        match (m.object, m.opcode) {
            (o, 0) if o == seat => pointer = first,
            (o, 1) if o == seat => keyboard = first,
            _ => {}
        }
    }
    (c, b, [seat, pointer, keyboard, layer, surface])
}

fn layer_corpus(ids: [u32; 5]) -> Vec<Vec<u8>> {
    let [seat, ptr, kb, layer, surface] = ids;
    let fx = |v: i32| v * 256;
    vec![
        msg(Writer::new(seat, 0).uint(3)),
        msg(Writer::new(layer, 0).uint(1).uint(1280).uint(32)),
        msg(Writer::new(layer, 0).uint(2).uint(0).uint(0)),
        msg(Writer::new(layer, 0).uint(3).uint(99_999).uint(99_999)),
        msg(Writer::new(layer, 1)),
        msg(Writer::new(ptr, 0)
            .uint(4)
            .uint(surface)
            .int(fx(10))
            .int(fx(5))),
        msg(Writer::new(ptr, 2).uint(0).int(fx(11)).int(fx(6))),
        msg(Writer::new(ptr, 3).uint(5).uint(0).uint(0x110).uint(1)),
        msg(Writer::new(ptr, 4).uint(0).uint(0).int(fx(15))),
        msg(Writer::new(ptr, 1).uint(6).uint(surface)),
        msg(Writer::new(kb, 1).uint(7).uint(surface).array(&[])),
        msg(Writer::new(kb, 3).uint(8).uint(0).uint(30).uint(1)),
        msg(Writer::new(kb, 2).uint(9).uint(surface)),
    ]
}

#[test]
fn mutated_layer_and_pointer_events_never_panic() {
    let mut r = Rng(0x2545_f491_4f6c_dd1d);
    for _ in 0..200 {
        let (mut c, mut b, ids) = layered();
        let corpus = layer_corpus(ids);
        b.set_nonblocking(true).expect("nonblocking");
        for _ in 0..10 {
            let mut m = corpus[r.below(corpus.len())].clone();
            for _ in 0..r.below(3) {
                mutate(&mut r, &mut m);
            }
            if b.write_all(&m).is_err() {
                break;
            }
            match c.dispatch() {
                Ok(_) => {
                    if let Some((w, h)) = c.surface_size(ids[3]) {
                        assert!(w <= 4096 && h <= 4096);
                    }
                }
                Err(_) => break,
            }
        }
    }
}

#[test]
fn unmutated_layer_events_make_a_bar_and_hear_the_pointer() {
    let (mut c, mut b, ids) = layered();
    for m in layer_corpus(ids)
        .iter()
        .take(2)
        .chain(layer_corpus(ids)[5..9].iter())
    {
        b.write_all(m).expect("write");
    }
    let mut pfd = libc::pollfd {
        fd: c.fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one pollfd we own.
    unsafe { libc::poll(&mut pfd, 1, 2000) };
    let changes = match c.dispatch() {
        Ok(ch) => ch,
        Err(e) => panic!("dispatch: {e}"),
    };
    assert!(changes.contains(&gh0st_wayland::Change::WindowReady(ids[3])));
    assert_eq!(c.surface_size(ids[3]), Some((1280, 32)));
    let pointer = changes
        .iter()
        .filter(|ch| matches!(ch, gh0st_wayland::Change::Pointer(..)))
        .count();
    assert_eq!(pointer, 4, "{changes:?}");
}
