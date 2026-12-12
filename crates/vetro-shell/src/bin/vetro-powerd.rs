//! `vetro-powerd` — the power ladder without a panel.
//!
//! Useful when the panel is not running (a tiling session that starts it on
//! demand) or when the compositor only offers idle information to a dedicated
//! client. It starts `vetro-screensaver` for dim/blank and runs `loginctl
//! lock-session` and `systemctl suspend` at the configured thresholds.
//!
//! On Wayland this needs `ext-idle-notify-v1`, which this backend does not bind
//! yet; the daemon then says so and exits instead of idling forever.

use std::process::{Child, Command};
use std::time::{Duration, Instant};
use vetro_core::config::{Config, PowerSettings};
use vetro_core::power::{PowerAction, PowerManager};
use vetro_shell::platform::{self, Platform};

fn main() {
    let (config, warnings) = Config::load();
    for warning in warnings {
        eprintln!("vetro-powerd: {warning}");
    }
    if !config.power.enabled {
        eprintln!("vetro-powerd: power saving is disabled in config.toml");
        return;
    }
    if let Err(err) = run(config.power) {
        eprintln!("vetro-powerd: {err}");
        std::process::exit(1);
    }
}

fn run(settings: PowerSettings) -> Result<(), String> {
    let mut platform = platform::connect()?;
    if platform.idle().is_none() {
        return Err(format!(
            "the {} backend cannot report idle time; the panel handles the power \
             ladder on its own. Wayland needs ext-idle-notify-v1.",
            platform.name()
        ));
    }
    let mut manager = PowerManager::new(settings);
    let mut saver: Option<Child> = None;
    let mut last = Instant::now();
    eprintln!("vetro-powerd: watching idle time on {}", platform.name());

    loop {
        let idle = platform.idle().unwrap_or_default();
        match manager.update(idle) {
            PowerAction::Dim => spawn_saver(&mut saver, "dim"),
            PowerAction::ScreenOff => spawn_saver(&mut saver, "blank"),
            PowerAction::Lock => {
                spawn_saver(&mut saver, "blank");
                let _ = Command::new("loginctl").arg("lock-session").status();
            }
            PowerAction::Suspend => {
                let _ = Command::new("systemctl").arg("suspend").status();
            }
            _ => {}
        }
        if let Some(child) = saver.as_mut() {
            if idle.as_secs() < 2 || matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                let _ = child.kill();
                let _ = child.wait();
                saver = None;
            }
        }
        let sleep = manager
            .time_to_next_rung(idle)
            .unwrap_or(Duration::from_secs(1))
            .min(Duration::from_secs(1));
        let _ = last;
        last = Instant::now();
        std::thread::sleep(sleep);
    }
}

fn spawn_saver(saver: &mut Option<Child>, mode: &str) {
    if saver.is_some() {
        return;
    }
    match Command::new("vetro-screensaver")
        .args(["--once", mode])
        .spawn()
    {
        Ok(child) => *saver = Some(child),
        Err(err) => eprintln!("vetro-powerd: cannot start vetro-screensaver: {err}"),
    }
}
