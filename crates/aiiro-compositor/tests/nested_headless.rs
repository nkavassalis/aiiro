//! Nested integration tier, headless shape (PLAN.md §6).
//!
//! Boots the real airoo compositor state machine (full global set from
//! `AnvilState::init`) on a private Wayland socket with no output and no
//! renderer — mapping a window needs neither — then drives the real
//! `aiiro-testclient` binary against it and asserts a toplevel maps.
//!
//! This is the tier that runs on GPU-less dev boxes (this container has no
//! /dev/dri; verified 2026-12-14). The pixel/rendering half of the nested
//! tier runs on the DGX Spark in phase 7.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use aiiro::state::{AnvilState, Backend};
use smithay::{
    input::keyboard::LedState,
    output::Output,
    reexports::calloop::EventLoop,
    reexports::wayland_server::{
        protocol::wl_shm::Format,
        protocol::wl_surface::WlSurface,
        Display,
    },
};

#[derive(Debug, Default)]
struct HeadlessData;

impl Backend for HeadlessData {
    fn seat_name(&self) -> String {
        String::from("aiiro-headless")
    }
    fn reset_buffers(&mut self, _output: &Output) {}
    fn early_import(&mut self, _surface: &WlSurface) {}
    fn update_led_state(&mut self, _led_state: LedState) {}
}

/// Locate a sibling binary in the same target dir as this test executable
/// (cargo test does not set CARGO_BIN_EXE_ for other workspace packages).
fn sibling_binary(name: &str) -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    // Walk up to the target profile dir (…/target/debug or …/target/release).
    let profile_dir = exe
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "debug" || n == "release"))
        .expect("target profile dir ancestor");
    let bin = profile_dir.join(name);
    assert!(bin.exists(), "{name} not built at {}", bin.display());
    bin
}

#[test]
fn nested_client_maps_window() {
    if cfg!(feature = "egl") {
        eprintln!("SKIP: this tier needs the pure-Rust wayland-server backend; run with --no-default-features");
        return;
    }

    // Private runtime dir for the socket (calloop's ListeningSocketSource
    // requires XDG_RUNTIME_DIR; the test env has none).
    let runtime_dir = std::env::temp_dir().join(format!("aiiro-test-{}", std::process::id()));
    std::fs::remove_dir_all(&runtime_dir).ok();
    std::fs::create_dir_all(&runtime_dir).unwrap();
    std::fs::set_permissions(&runtime_dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);

    let mut event_loop = EventLoop::try_new().unwrap();
    let display = Display::new().unwrap();
    let mut state = AnvilState::init(display, event_loop.handle(), HeadlessData::default(), true);

    // AnvilState::init advertises no shm formats; the test client paints
    // Argb8888, so advertise exactly that (same call the GL backends make
    // with renderer.shm_formats()).
    state.shm_state.update_formats(vec![Format::Argb8888]);

    let socket = state.socket_name.clone().expect("socket name from init");

    let mut child = Command::new(sibling_binary("aiiro-testclient"))
        .env("XDG_RUNTIME_DIR", &runtime_dir)
        .env("WAYLAND_DISPLAY", &socket)
        .args(["--width", "320", "--height", "240", "--lifetime-secs", "3"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn airoo-testclient");

    // Drive the compositor until the client exits on its own (its
    // --lifetime-secs outlives the map handshake) or hard timeout. The
    // client only exits 0 after acking configure + attaching a buffer,
    // so waiting on the process is waiting on the full handshake.
    let deadline = Instant::now() + Duration::from_secs(10);
    let status;
    loop {
        event_loop
            .dispatch(Some(Duration::from_millis(50)), &mut state)
            .unwrap();
        // Queueing happens on dispatch; sockets only see bytes on flush
        // (the GL backends do this in their render loops).
        state.display_handle.flush_clients().unwrap();
        if child.try_wait().unwrap().is_some() || Instant::now() >= deadline {
            let _ = child.kill();
            status = child.wait_with_output().unwrap();
            break;
        }
    }
    let out = status;
    std::fs::remove_dir_all(&runtime_dir).ok();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        state.space.elements().next().is_some(),
        "no toplevel ever mapped.\n--- client stdout ---\n{stdout}\n--- client stderr ---\n{stderr}"
    );
    // The client only prints this line after acking configure + attaching a
    // buffer — the full map handshake completed.
    assert!(
        stdout.contains("mapped 'aiiro-testclient' 320x240"),
        "client never reported a painted map; stdout was: {stdout}"
    );
}
