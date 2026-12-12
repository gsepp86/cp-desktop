//! `vetro-panel` — the shell itself.
//!
//! Run it from your compositor's autostart:
//!
//! ```text
//! exec-once = vetro-panel          # sway/hyprland
//! ```
//!
//! or from `~/.xsession` / your X11 session's startup file.

fn main() {
    if std::env::args().any(|arg| arg == "--version" || arg == "-V") {
        println!("vetro-panel {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if std::env::args().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "vetro-panel {}\n\
             \n\
             A Windows 11 flavoured panel for Wayland and X11.\n\
             \n\
             Environment:\n\
             \x20 VETRO_SCALE   force the UI scale (default: 1.0, or GDK_SCALE)\n\
             \x20 VETRO_THEME   dark/light, overrides the config when auto\n\
             \n\
             Commands: `vetro-ipc` style one-liners are not installed yet; use\n\
             `echo '{{\"cmd\":\"toggle-start\"}}' | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/vetro/ipc.sock`.",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    match vetro_shell::Shell::new() {
        Ok(shell) => {
            if let Err(err) = shell.run() {
                eprintln!("vetro-panel: {err}");
                std::process::exit(1);
            }
        }
        Err(err) => {
            eprintln!("vetro-panel: {err}");
            std::process::exit(1);
        }
    }
}
