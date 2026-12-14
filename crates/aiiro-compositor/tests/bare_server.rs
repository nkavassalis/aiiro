//! Isolate: does a bare wayland-server Display + calloop dispatch client
//! requests AND deliver responses in this environment? No smithay shell.

use std::sync::Arc;

use smithay::reexports::calloop::{generic::Generic, EventLoop, Interest, Mode, PostAction};
use smithay::reexports::wayland_server::{
    backend::ClientData,
    protocol::wl_shm::WlShm,
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, Resource,
};
use smithay::wayland::socket::ListeningSocketSource;

#[derive(Debug)]
struct ClientDat;
impl ClientData for ClientDat {}

struct State {
    dh: DisplayHandle,
    events: usize,
}

impl Dispatch<WlShm, ()> for State {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &WlShm,
        _request: <WlShm as Resource>::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        state.events += 1;
    }
}

impl GlobalDispatch<WlShm, ()> for State {
    fn bind(
        state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        _resource: smithay::reexports::wayland_server::New<WlShm>,
        _global_data: &(),
        _data_init: &mut DataInit<'_, Self>,
    ) {
        state.events += 100;
    }
}

#[test]
fn bare_server_dispatches_and_responds() {
    if cfg!(feature = "egl") {
        eprintln!("SKIP: this tier needs the pure-Rust wayland-server backend; run with --no-default-features");
        return;
    }

    let rt = format!("/tmp/aiiro-bare-test-rt-{}", std::process::id());
    std::fs::remove_dir_all(&rt).ok();
    std::fs::create_dir_all(&rt).unwrap();
    std::fs::set_permissions(&rt, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);

    let mut event_loop = EventLoop::try_new().unwrap();
    let handle = event_loop.handle();
    let display = Display::new().unwrap();
    let dh = display.handle();

    let source = ListeningSocketSource::new_auto().unwrap();
    let socket_name = source.socket_name().to_string_lossy().into_owned();
    handle
        .insert_source(source, |stream, _, state: &mut State| {
            let _client = state.dh.insert_client(stream, Arc::new(ClientDat)).unwrap();
            state.events += 1000; // marker: accepted
        })
        .unwrap();

    let mut state = State { dh, events: 0 };
    state.dh.create_global::<State, WlShm, _>(1, ());

    handle
        .insert_source(
            Generic::new(display, Interest::READ, Mode::Level),
            |_, display, state| {
                unsafe {
                    state.events += display.get_mut().dispatch_clients(state).unwrap();
                    state.dh.flush_clients().unwrap();
                }
                Ok(PostAction::Continue)
            },
        )
        .unwrap();

    // Raw client: connect and send wl_display.get_registry(new_id=2).
    let mut sock = std::os::unix::net::UnixStream::connect(format!("{rt}/{socket_name}")).unwrap();
    {
        use std::io::Write;
        sock.write_all(&1u32.to_ne_bytes()).unwrap();
        sock.write_all(&((12u32 << 16) | 1u32).to_ne_bytes()).unwrap();
        sock.write_all(&2u32.to_ne_bytes()).unwrap();
        sock.flush().unwrap();
    }

    // Read whatever the server sends back (expect registry.global for wl_shm).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut buf = Vec::new();
    sock.set_nonblocking(true).unwrap();
    while std::time::Instant::now() < deadline {
        event_loop
            .dispatch(Some(std::time::Duration::from_millis(50)), &mut state)
            .unwrap();
        let mut tmp = [0u8; 4096];
        match std::io::Read::read(&mut sock, &mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("read error: {e}"),
        }
        if !buf.is_empty() {
            break;
        }
    }
    std::fs::remove_dir_all(&rt).ok();
    assert!(
        !buf.is_empty(),
        "server accepted (events={}) but sent ZERO bytes back to the client after get_registry",
        state.events
    );
    // Decode first event header: expect obj=2 (our registry), opcode=0 (global).
    let (obj, size, opcode) = if buf.len() >= 8 {
        let o = u32::from_ne_bytes(buf[0..4].try_into().unwrap());
        let w = u32::from_ne_bytes(buf[4..8].try_into().unwrap());
        (o, w >> 16, w & 0xffff)
    } else {
        panic!("short reply: {buf:?}")
    };
    assert_eq!((obj, opcode), (2, 0), "unexpected first event (size={size}): {buf:?}");

}
