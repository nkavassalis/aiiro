static POSSIBLE_BACKENDS: &[&str] = &[
    #[cfg(feature = "winit")]
    "--winit : Run aiiro as a X11 or Wayland client using winit.",
    #[cfg(feature = "udev")]
    "--tty-udev : Run aiiro as a tty udev client (requires root if without logind).",
    #[cfg(feature = "x11")]
    "--x11 : Run aiiro as an X11 client.",
];

/// Phase 7 (2026-12-14): crash forensics on bare metal needs the log
/// ON DISK — a compositor that dies takes its terminal scrollback with
/// it. `AIIRO_LOG_FILE=/path` tees every line to stderr AND the file
/// (append, created if missing). Deliberately no tracing-appender
/// dependency: a Mutex<File> tee is 25 lines and one less supply chain
/// link.
#[derive(Clone)]
struct TeeWriter {
    file: std::sync::Arc<std::sync::Mutex<std::fs::File>>,
}

impl std::io::Write for TeeWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        // A failed disk write must never take the compositor down.
        if let Ok(mut f) = self.file.lock() {
            let _ = f.write_all(buf);
        }
        std::io::stderr().write_all(buf)?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        if let Ok(mut f) = self.file.lock() {
            let _ = f.flush();
        }
        std::io::stderr().flush()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for TeeWriter {
    type Writer = TeeWriter;
    fn make_writer(&'a self) -> TeeWriter {
        self.clone()
    }
}

fn tee_writer() -> Option<TeeWriter> {
    let path = std::env::var("AIIRO_LOG_FILE").ok()?;
    match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => Some(TeeWriter {
            file: std::sync::Arc::new(std::sync::Mutex::new(file)),
        }),
        Err(e) => {
            eprintln!("AIIRO_LOG_FILE={path} not usable ({e}); logging to stderr only");
            None
        }
    }
}

fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    match tee_writer() {
        Some(w) => tracing_subscriber::fmt().compact().with_env_filter(filter).with_writer(w).init(),
        None => tracing_subscriber::fmt().compact().with_env_filter(filter).init(),
    }

    let arg = ::std::env::args().nth(1);
    match arg.as_ref().map(|s| &s[..]) {
        #[cfg(feature = "winit")]
        Some("--winit") => {
            tracing::info!("Starting aiiro with winit backend");
            aiiro::winit::run_winit();
        }
        #[cfg(feature = "udev")]
        Some("--tty-udev") => {
            tracing::info!("Starting aiiro on a tty using udev");
            aiiro::udev::run_udev();
        }
        #[cfg(feature = "x11")]
        Some("--x11") => {
            tracing::info!("Starting aiiro with x11 backend");
            aiiro::x11::run_x11();
        }
        Some(other) => {
            tracing::error!("Unknown backend: {}", other);
        }
        None => {
            #[allow(clippy::disallowed_macros)]
            {
                println!("USAGE: aiiro-compositor --backend");
                println!();
                println!("Possible backends are:");
                for b in POSSIBLE_BACKENDS {
                    println!("\t{}", b);
                }
            }
        }
    }
}
