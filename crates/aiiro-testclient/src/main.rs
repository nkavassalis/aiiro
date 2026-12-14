//! Minimal xdg-shell client for airoo's nested integration tier
//! (the house `-m ui` analogue — see PLAN.md §6).
//!
//! Connects to $WAYLAND_DISPLAY, maps a solid IRIX-gray window of a
//! requested size, acks the initial configure, paints an ARGB8888 shm
//! buffer, keeps it mapped for `--lifetime-secs`, then exits 0.
//! Any protocol failure exits non-zero. If the compositor sends
//! xdg_toplevel.close we exit 0 early (compositor-initiated close works).
//!
//! Usage: airoo-testclient [--width N] [--height N] [--lifetime-secs N] [--title S]

use std::os::fd::AsFd;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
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
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial, .. } = event {
            xdg_surface.ack_configure(serial);
            if !state.painted {
                if let (Some(surface), Some(buffer)) = (&state.surface, &state.buffer) {
                    surface.attach(Some(buffer), 0, 0);
                    surface.commit();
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
        if let xdg_toplevel::Event::Close = event {
            let _ = state.tx.send(Msg::Close);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut width = 320u32;
    let mut height = 240u32;
    let mut lifetime = 5u64;
    let mut title = String::from("aiiro-testclient");
    while let Some(a) = args.next() {
        let mut take = || -> Result<String, Box<dyn std::error::Error>> {
            args.next().ok_or_else(|| format!("{a} needs a value").into())
        };
        match a.as_str() {
            "--width" => width = take()?.parse()?,
            "--height" => height = take()?.parse()?,
            "--lifetime-secs" => lifetime = take()?.parse()?,
            "--title" => title = take()?,
            other => return Err(format!("unknown arg {other}").into()),
        }
    }

    let conn = Connection::connect_to_env()?;
    let (tx, rx): (Sender<Msg>, Receiver<Msg>) = channel();
    let mut state = State { tx, surface: None, buffer: None, xdg_surface: None, painted: false };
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

    // Solid IRIX-gray buffer up front; attached on first configure.
    let mut file = tempfile::tempfile()?;
    draw_gray(&mut file, width, height)?;
    let pool = shm.create_pool(file.as_fd(), (width * height * 4) as i32, &qh, ());
    let buffer = pool.create_buffer(
        0,
        width as i32,
        height as i32,
        (width * 4) as i32,
        wl_shm::Format::Argb8888,
        &qh,
        (),
    );
    state.buffer = Some(buffer);

    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let toplevel = xdg_surface.get_toplevel(&qh, ());
    toplevel.set_title(title.clone());
    toplevel.set_app_id(String::from("aiiro-testclient"));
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
