//! Shared harness for the nested integration tier (all `tests/*.rs`).
//!
//! Boots the real aiiro compositor state machine (full global set from
//! `AnvilState::init`) on a private Wayland socket with no output and no
//! renderer, and spawns real `aiiro-testclient` binaries against it.
//!
//! Every nested test MUST start with the `egl`-feature guard: the system
//! libwayland server backend (smithay `use_system_lib`, pulled in by our
//! `egl` feature) never delivers flushed events nested on this box
//! (docs/spike-0.md bug #3), so the tier only runs on the pure-Rust server
//! backend (`cargo test --no-default-features`).

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use aiiro::headless::HeadlessData;
use aiiro::state::AnvilState;
use smithay::{
    reexports::calloop::EventLoop,
    reexports::wayland_server::{protocol::wl_shm::Format, Display},
};

/// Print SKIP and return true when built with the system-lib server backend.
#[macro_export]
macro_rules! skip_if_system_lib {
    () => {
        if cfg!(feature = "egl") {
            eprintln!("SKIP: this tier needs the pure-Rust wayland-server backend; run with --no-default-features");
            return;
        }
    };
}

/// A booted compositor + its private runtime dir + event loop.
pub struct Harness {
    pub event_loop: EventLoop<'static, AnvilState<HeadlessData>>,
    pub state: AnvilState<HeadlessData>,
    pub runtime_dir: PathBuf,
}

impl Harness {
    #[allow(dead_code)] // each integration-test binary compiles its own copy of this module
    pub fn boot() -> Self {
        Self::boot_with_config(None)
    }

    /// Boot with a `config.toml` (written under the boot lock, pointed
    /// at via `AIIRO_CONFIG` — process-global env, so it MUST happen
    /// inside the lock).
    pub fn boot_with_config(config_toml: Option<&str>) -> Self {
        // XDG_RUNTIME_DIR is process-global but calloop reads it when the
        // listening socket is created — parallel test threads must not
        // swap it under each other (observed: PermissionDenied / lost
        // sockets when one thread's dir replaced another's mid-bind).
        static BOOT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _boot_guard = BOOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // Private runtime dir for the socket (calloop's ListeningSocketSource
        // requires XDG_RUNTIME_DIR; the test env has none).
        // Unique per TEST THREAD (the harness runs tests as threads of one
        // process — a pid-only name raced: one test's remove_dir_all deleted
        // another's live socket dir -> ListeningSocketSource PermissionDenied).
        // Short by necessity: the Wayland socket lives inside this dir and
        // the whole path must fit SUN_LEN (~108 bytes) — full test names
        // overflowed it ("path must be shorter than SUN_LEN").
        let unique = std::thread::current()
            .name()
            .unwrap_or("main")
            .rsplit("::")
            .next()
            .unwrap_or("t")
            .chars()
            .take(6)
            .collect::<String>();
        let runtime_dir = std::env::temp_dir().join(format!(
            "ai-{}-{}-{:x}",
            std::process::id() % 100000,
            unique,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
                % 0xFFFF_FFFF
        ));
        std::fs::remove_dir_all(&runtime_dir).ok();
        std::fs::create_dir_all(&runtime_dir).unwrap();
        std::fs::set_permissions(&runtime_dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);

        match config_toml {
            Some(text) => {
                let cfg_dir = runtime_dir.join("aiiro");
                std::fs::create_dir_all(&cfg_dir).unwrap();
                let cfg = cfg_dir.join("config.toml");
                std::fs::write(&cfg, text).unwrap();
                std::env::set_var("AIIRO_CONFIG", &cfg);
            }
            None => {
                std::env::remove_var("AIIRO_CONFIG");
            }
        }

        let event_loop = EventLoop::try_new().unwrap();
        let display = Display::new().unwrap();
        let mut state = AnvilState::init(display, event_loop.handle(), HeadlessData, true);

        // AnvilState::init advertises no shm formats; the test client paints
        // Argb8888, so advertise exactly that (same call the GL backends make
        // with renderer.shm_formats()).
        state.shm_state.update_formats(vec![Format::Argb8888]);
        // Focus/raise hit-testing runs through outputs; without one the
        // space has no geometry and element_under never matches.
        aiiro::headless::map_headless_output(&mut state, 1280, 1024);

        Self { event_loop, state, runtime_dir }
    }

    /// Spawn a test client with the given title/size and lifetime.
    #[allow(dead_code)] // each integration-test binary compiles its own copy of this module
    pub fn spawn_client(&self, title: &str, width: u32, height: u32, lifetime_secs: u64) -> Child {
        self.spawn_client_opts(title, width, height, lifetime_secs, false)
    }

    /// `ssd = true` passes `--ssd`: the client requests server-side
    /// decoration (the Phase-2 xdg-decoration path).
    pub fn spawn_client_opts(
        &self,
        title: &str,
        width: u32,
        height: u32,
        lifetime_secs: u64,
        ssd: bool,
    ) -> Child {
        let display = self.state.socket_name.clone().expect("socket from init");
        let mut cmd = Command::new(sibling_binary("aiiro-testclient"));
        cmd.env("XDG_RUNTIME_DIR", &self.runtime_dir)
            .env("WAYLAND_DISPLAY", display)
            .args([
                "--width",
                &width.to_string(),
                "--height",
                &height.to_string(),
                "--lifetime-secs",
                &lifetime_secs.to_string(),
                "--title",
                title,
            ]);
        if ssd {
            cmd.arg("--ssd");
        }
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn aiiro-testclient")
    }

    /// Pump the compositor until `cond` holds or the deadline passes.
    /// The client only prints its `mapped` line after configure-ack +
    /// attach, so conditions on client stdout mean a full handshake.
    pub fn pump_until(&mut self, timeout: Duration, cond: impl Fn(&mut Self) -> bool) {
        let deadline = Instant::now() + timeout;
        loop {
            self.event_loop
                .dispatch(Some(Duration::from_millis(50)), &mut self.state)
                .unwrap();
            // Queueing happens on dispatch; sockets only see bytes on flush
            // (the GL backends do this in their render loops).
            self.state.display_handle.flush_clients().unwrap();
            if cond(self) || Instant::now() >= deadline {
                return;
            }
        }
    }

    /// Pump until the child exits (or timeout), then reap it.
    #[allow(dead_code)] // each integration-test binary compiles its own copy of this module
    pub fn pump_until_child_exit(&mut self, child: &mut Option<Child>, timeout: Duration) -> std::io::Result<std::process::Output> {
        let deadline = Instant::now() + timeout;
        loop {
            self.event_loop
                .dispatch(Some(Duration::from_millis(50)), &mut self.state)
                .unwrap();
            self.state.display_handle.flush_clients().unwrap();
            let done = child.as_mut().unwrap().try_wait().unwrap().is_some();
            if done || Instant::now() >= deadline {
                let _ = child.as_mut().unwrap().kill();
                let out = child.take().unwrap().wait_with_output()?;
                // Drain the last requests the client flushed just before
                // exiting (the mapped-buffer commit rides the same flush as
                // the process teardown).
                let settle = Instant::now() + Duration::from_millis(500);
                while Instant::now() < settle {
                    self.event_loop
                        .dispatch(Some(Duration::from_millis(20)), &mut self.state)
                        .unwrap();
                    self.state.display_handle.flush_clients().unwrap();
                }
                return Ok(out);
            }
        }
    }

    #[allow(dead_code)] // each integration-test binary compiles its own copy of this module
    pub fn cleanup(&self) {
        std::fs::remove_dir_all(&self.runtime_dir).ok();
    }
}

/// Locate a sibling binary in the same target dir as this test executable
/// (cargo test does not set CARGO_BIN_EXE_ for other workspace packages).
pub fn sibling_binary(name: &str) -> PathBuf {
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
