//! Minimal xdg-shell client for aiiro's nested integration tier
//! (the house `-m ui` analogue — see PLAN.md §6).
//!
//! Connects to $WAYLAND_DISPLAY, maps a solid IRIX-gray window of a
//! requested size, acks the initial configure, paints an ARGB8888 shm
//! buffer, keeps it mapped for `--lifetime-secs`, then exits 0.
//! Any protocol failure exits non-zero. If the compositor sends
//! xdg_toplevel.close we exit 0 early (compositor-initiated close works).
//!
//! Usage: aiiro-testclient [--width N] [--height N] [--lifetime-secs N] [--title S]

use std::os::fd::AsFd;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::decoration::zv1::client::{
    zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

/// IRIX face gray, pre-multiplied ARGB — the pixel the fidelity tests will
/// grep for first when checking a frame was drawn around the right hole.
const IRIX_GRAY: u32 = 0xFF_B3_B3_B3;

enum Msg {
    Configure,
    Close,
}

struct State {
    tx: Sender<Msg>,
    surface: Option<wl_surface::WlSurface>,
    buffer: Option<wl_buffer::WlBuffer>,
    xdg_surface: Option<xdg_surface::XdgSurface>,
    shm: Option<wl_shm::WlShm>,
    /// Every pool+backing file ever created, kept alive for the client's
    /// whole life: the compositor reads pool contents on demand
    /// (SIGBUS-guarded), so a pool must outlive every use of its buffers.
    _pools: Vec<(wl_shm_pool::WlShmPool, std::fs::File)>,
    /// Size from the last xdg_toplevel.configure (0,0 means "unsettled").
    pending_size: Option<(i32, i32)>,
    current_size: (i32, i32),
    painted: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: ignore zxdg_decoration_manager_v1::ZxdgDecorationManagerV1);
delegate_noop!(State: ignore zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1);

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        wm_base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        xdg_surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial, .. } = event {
            xdg_surface.ack_configure(serial);
            // Respond to EVERY configure (not just the first) like a real
            // toolkit: new buffer at the configured size,
            // set_window_geometry, attach, commit. A resize is only real
            // once the client commits at the new size.
            let (w, h) = state
                .pending_size
                .take()
                .unwrap_or(state.current_size);
            let (w, h) = (w.max(1), h.max(1));
            let (Some(surface), Some(shm)) = (state.surface.clone(), state.shm.clone()) else {
                return;
            };
            {
                let buffer = match paint_gray(state, &shm, qh, w as u32, h as u32) {
                    Ok(b) => b,
                    Err(e) => {
                        eprintln!("aiiro-testclient: buffer at {w}x{h} failed: {e}");
                        return;
                    }
                };
                state.buffer = Some(buffer.clone());
                xdg_surface.set_window_geometry(0, 0, w, h);
                surface.attach(Some(&buffer), 0, 0);
                surface.commit();
                state.current_size = (w, h);
                // wayland-client queues writes lazily; without this flush
                // the commit can sit in the userspace buffer until exit and
                // the compositor never sees it (dispatch_pending neither
                // reads nor flushes).
                conn.flush().ok();
                if !state.painted {
                    state.painted = true;
                    let _ = state.tx.send(Msg::Configure);
                }
            }
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                // 0x0 means "client picks"; keep the current size then.
                if width > 0 && height > 0 {
                    state.pending_size = Some((width, height));
                }
            }
            xdg_toplevel::Event::Close => {
                let _ = state.tx.send(Msg::Close);
            }
            _ => {}
        }
    }
}

/// Allocate + paint a fresh shm buffer at `width`x`height`; the pool and
/// its backing file are parked in `state` so they outlive every use of the
/// returned buffer.
fn paint_gray(
    state: &mut State,
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<State>,
    width: u32,
    height: u32,
) -> Result<wl_buffer::WlBuffer, Box<dyn std::error::Error>> {
    let mut file = tempfile::tempfile()?;
    draw_gray(&mut file, width, height)?;
    let pool = shm.create_pool(file.as_fd(), (width * height * 4) as i32, qh, ());
    let buffer = pool.create_buffer(
        0,
        width as i32,
        height as i32,
        (width * 4) as i32,
        wl_shm::Format::Argb8888,
        qh,
        (),
    );
    state._pools.push((pool, file));
    Ok(buffer)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut width = 320u32;
    let mut height = 240u32;
    let mut lifetime = 5u64;
    let mut title = String::from("aiiro-testclient");
    let mut ssd = false;
    while let Some(a) = args.next() {
        let mut take = || -> Result<String, Box<dyn std::error::Error>> {
            args.next().ok_or_else(|| format!("{a} needs a value").into())
        };
        match a.as_str() {
            "--width" => width = take()?.parse()?,
            "--height" => height = take()?.parse()?,
            "--lifetime-secs" => lifetime = take()?.parse()?,
            "--title" => title = take()?,
            "--ssd" => ssd = true,
            other => return Err(format!("unknown arg {other}").into()),
        }
    }

    let conn = Connection::connect_to_env()?;
    let (tx, rx): (Sender<Msg>, Receiver<Msg>) = channel();
    let mut state = State {
        tx,
        surface: None,
        buffer: None,
        xdg_surface: None,
        shm: None,
        _pools: Vec::new(),
        pending_size: None,
        current_size: (width as i32, height as i32),
        painted: false,
    };
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();

    let compositor: wl_compositor::WlCompositor = globals
        .bind(&qh, 1..=6, ())
        .map_err(|e| format!("no wl_compositor: {e}"))?;
    let wm_base: xdg_wm_base::XdgWmBase = globals
        .bind(&qh, 1..=6, ())
        .map_err(|e| format!("no xdg_wm_base (aiiro must advertise it): {e}"))?;
    let shm: wl_shm::WlShm = globals
        .bind(&qh, 1..=1, ())
        .map_err(|e| format!("no wl_shm: {e}"))?;

    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let toplevel = xdg_surface.get_toplevel(&qh, ());
    toplevel.set_title(title.clone());
    toplevel.set_app_id(String::from("aiiro-testclient"));
    if ssd {
        // Ask the compositor to decorate (the Phase-2 SSD path). The
        // compositor answers with a configure at the server-side mode;
        // our usual "ack + commit on every configure" then applies.
        let mgr: zxdg_decoration_manager_v1::ZxdgDecorationManagerV1 = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("no zxdg_decoration_manager_v1: {e}"))?;
        let deco = mgr.get_toplevel_decoration(&toplevel, &qh, ());
        deco.set_mode(zxdg_toplevel_decoration_v1::Mode::ServerSide);
    }
    state.shm = Some(shm);
    state.surface = Some(surface);
    state.xdg_surface = Some(xdg_surface);
    state.surface.as_ref().unwrap().commit(); conn.flush().map_err(|e| format!("flush: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(lifetime);
    loop {
        if Instant::now() >= deadline {
            println!("aiiro-testclient: lifetime over, exiting");
            return Ok(());
        }
        // wayland-client 0.31: dispatch_pending only drains the *already-read*
        // queue; socket reads happen via prepare_read()/read(). Poll the
        // guard's connection_fd (create the guard BEFORE polling, per the
        // library's multi-thread read-sync contract).
        if let Some(guard) = queue.prepare_read() {
            let raw = {
                let fd = guard.connection_fd();
                <std::os::fd::BorrowedFd as std::os::fd::AsRawFd>::as_raw_fd(&fd)
            };
            let mut pfd = libc::pollfd { fd: raw, events: libc::POLLIN, revents: 0 };
            let r = unsafe { libc::poll(&mut pfd, 1, 20) };
            if r > 0 {
                guard.read().map_err(|e| format!("read: {e}"))?;
            }
            // Dropping the guard cancels the prepared read otherwise.
        }
        queue.dispatch_pending(&mut state)?;
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Msg::Close) => {
                println!("aiiro-testclient: compositor asked to close");
                return Ok(());
            }
            Ok(Msg::Configure) => {
                println!("aiiro-testclient: mapped '{title}' {width}x{height}");
            }
            _ => {}
        }
    }
}

fn draw_gray(tmp: &mut std::fs::File, width: u32, height: u32) -> std::io::Result<()> {
    use std::io::{BufWriter, Write};
    let mut buf = BufWriter::new(tmp);
    let px = IRIX_GRAY.to_le_bytes(); // ARGB8888 little-endian: B,G,R,A
    let row: Vec<u8> = px.iter().copied().cycle().take((width * 4) as usize).collect();
    for _ in 0..height {
        buf.write_all(&row)?;
    }
    buf.flush()
}
