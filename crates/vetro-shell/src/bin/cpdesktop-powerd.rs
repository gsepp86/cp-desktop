//! `cpdesktop-powerd` — the power ladder without a panel.
//!
//! Useful when the panel is not running (a tiling session that starts it on
//! demand) or when the compositor only offers idle information to a dedicated
//! client. It starts `cpdesktop-screensaver` for dim/blank and runs `loginctl
//! lock-session` and `systemctl suspend` at the configured thresholds.
//!
//! On Wayland this needs `ext-idle-notify-v1`, which this backend does not bind
//! yet; the daemon then says so and exits instead of idling forever.

use std::process::{Child, Command};
use std::time::{Duration, Instant};
use vetro_core::config::Config;
use vetro_core::power::{PowerAction, PowerManager};
use vetro_shell::platform::{self};

fn main() {
    let (config, warnings) = Config::load();
    for warning in warnings {
        eprintln!("cpdesktop-powerd: {warning}");
    }
    if !config.power.enabled {
        eprintln!("cpdesktop-powerd: power saving is disabled in config.toml");
        return;
    }
    if let Err(err) = run() {
        eprintln!("cpdesktop-powerd: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut platform = platform::connect()?;
    if platform.idle().is_none() {
        return Err(format!(
            "the {} backend cannot report idle time; the panel handles the power \
             ladder on its own. Wayland needs ext-idle-notify-v1.",
            platform.name()
        ));
    }
    let mut manager = PowerManager::new(Config::load().0.power);
    let mut saver: Option<Child> = None;
    let mut last = Instant::now();
    eprintln!("cpdesktop-powerd: watching idle time on {}", platform.name());

    let mut last_reload = Instant::now();
    loop {
        // Pick up threshold changes without a restart.
        if last_reload.elapsed() > Duration::from_secs(5) {
            last_reload = Instant::now();
            manager.set_settings(Config::load().0.power);
        }
        let Some(idle) = platform.idle() else {
            eprintln!("cpdesktop-powerd: idle time no longer available; exiting");
            if let Some(child) = saver.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            return Ok(());
        };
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
    if let Some(child) = saver.as_mut() {
        if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
            *saver = None;
        }
    }
    if saver.is_some() {
        return;
    }
    match Command::new("cpdesktop-screensaver")
        .args(["--once", mode])
        .spawn()
    {
        Ok(child) => *saver = Some(child),
        Err(err) => eprintln!("cpdesktop-powerd: cannot start cpdesktop-screensaver: {err}"),
    }
}
