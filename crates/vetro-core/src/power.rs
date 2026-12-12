//! Power saving policy: idle time in, transitions out.
//!
//! The policy is a ladder — dim, screen off, lock, suspend — and every rung is
//! only entered once. Keeping it separate from the daemons means the same code
//! drives the Wayland and the X11 path.

use crate::config::PowerSettings;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    None,
    Dim,
    Undim,
    ScreenOff,
    ScreenOn,
    Lock,
    Suspend,
}

impl PowerAction {
    pub fn label(self) -> &'static str {
        match self {
            PowerAction::None => "none",
            PowerAction::Dim => "dim",
            PowerAction::Undim => "undim",
            PowerAction::ScreenOff => "screen-off",
            PowerAction::ScreenOn => "screen-on",
            PowerAction::Lock => "lock",
            PowerAction::Suspend => "suspend",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rung {
    Awake,
    Dimmed,
    ScreenOff,
    Locked,
    Suspended,
}

pub struct PowerManager {
    settings: PowerSettings,
    rung: Rung,
    inhibited: bool,
}

impl PowerManager {
    pub fn new(settings: PowerSettings) -> Self {
        Self {
            settings,
            rung: Rung::Awake,
            inhibited: false,
        }
    }

    pub fn settings(&self) -> &PowerSettings {
        &self.settings
    }

    pub fn set_settings(&mut self, settings: PowerSettings) {
        self.settings = settings;
        // A changed ladder may put us above the new thresholds; the next
        // `update` call sorts it out.
        self.rung = Rung::Awake;
    }

    /// Fullscreen apps and media players say "do not sleep".
    pub fn set_inhibited(&mut self, inhibited: bool) {
        self.inhibited = inhibited;
    }

    pub fn is_dimmed(&self) -> bool {
        matches!(self.rung, Rung::Dimmed)
    }

    pub fn update(&mut self, idle: Duration) -> PowerAction {
        if !self.settings.enabled {
            if self.rung != Rung::Awake {
                self.rung = Rung::Awake;
                return PowerAction::Undim;
            }
            return PowerAction::None;
        }
        if self.inhibited {
            if self.rung == Rung::Dimmed || self.rung == Rung::ScreenOff {
                self.rung = Rung::Awake;
                return PowerAction::Undim;
            }
            return PowerAction::None;
        }
        let idle_secs = idle.as_secs();
        let reached = ladder_position(&self.settings, idle_secs);
        if reached <= self.rung {
            // Idle dropped back to the top of the ladder.
            if self.rung != Rung::Awake && idle_secs < self.settings.dim_after_secs {
                let previous = self.rung;
                self.rung = Rung::Awake;
                return if matches!(previous, Rung::Dimmed | Rung::ScreenOff) {
                    PowerAction::Undim
                } else {
                    PowerAction::None
                };
            }
            return PowerAction::None;
        }
        self.rung = reached;
        match reached {
            Rung::Dimmed => PowerAction::Dim,
            Rung::ScreenOff => PowerAction::ScreenOff,
            Rung::Locked => PowerAction::Lock,
            Rung::Suspended => PowerAction::Suspend,
            Rung::Awake => PowerAction::None,
        }
    }

    /// How long until the next rung, so the daemon can sleep instead of polling.
    pub fn time_to_next_rung(&self, idle: Duration) -> Option<Duration> {
        if !self.settings.enabled || self.inhibited {
            return None;
        }
        let idle_secs = idle.as_secs();
        let candidates = [
            self.settings.dim_after_secs,
            self.settings.screen_off_after_secs,
            self.settings.lock_after_secs,
            self.settings.suspend_after_secs,
        ];
        candidates
            .into_iter()
            .filter(|target| *target > idle_secs && *target > 0)
            .min()
            .map(|target| Duration::from_secs(target - idle_secs))
    }
}

fn ladder_position(settings: &PowerSettings, idle_secs: u64) -> Rung {
    // Thresholds can be out of order in a hand-edited config; take the max of
    // the rungs already passed so the ladder is still monotonic.
    let mut position = Rung::Awake;
    if settings.dim_after_secs > 0 && idle_secs >= settings.dim_after_secs {
        position = Rung::Dimmed;
    }
    if settings.screen_off_after_secs > 0 && idle_secs >= settings.screen_off_after_secs {
        position = Rung::ScreenOff;
    }
    if settings.lock_after_secs > 0 && idle_secs >= settings.lock_after_secs {
        position = Rung::Locked;
    }
    if settings.suspend_after_secs > 0 && idle_secs >= settings.suspend_after_secs {
        position = Rung::Suspended;
    }
    position
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> PowerSettings {
        PowerSettings {
            enabled: true,
            dim_after_secs: 10,
            dim_level: 0.3,
            screen_off_after_secs: 20,
            lock_after_secs: 30,
            suspend_after_secs: 0,
            battery_suspend_at: 0,
            inhibit_fullscreen: true,
        }
    }

    #[test]
    fn walks_the_ladder_once() {
        let mut manager = PowerManager::new(settings());
        assert_eq!(manager.update(Duration::from_secs(0)), PowerAction::None);
        assert_eq!(manager.update(Duration::from_secs(11)), PowerAction::Dim);
        assert_eq!(manager.update(Duration::from_secs(12)), PowerAction::None);
        assert_eq!(
            manager.update(Duration::from_secs(21)),
            PowerAction::ScreenOff
        );
        assert_eq!(manager.update(Duration::from_secs(31)), PowerAction::Lock);
        assert_eq!(manager.update(Duration::from_secs(40)), PowerAction::None);
    }

    #[test]
    fn waking_up_clears_the_overlay() {
        let mut manager = PowerManager::new(settings());
        manager.update(Duration::from_secs(21));
        assert_eq!(manager.update(Duration::from_secs(0)), PowerAction::Undim);
    }

    #[test]
    fn inhibition_holds_the_ladder() {
        let mut manager = PowerManager::new(settings());
        manager.set_inhibited(true);
        assert_eq!(manager.update(Duration::from_secs(120)), PowerAction::None);
        manager.set_inhibited(false);
        // Coming back from a long inhibition runs the ladder to where the idle
        // time says it belongs, one transition at a time: 120 s is past the lock
        // threshold, so that is the rung we land on.
        assert_eq!(manager.update(Duration::from_secs(120)), PowerAction::Lock);
        assert_eq!(manager.update(Duration::from_secs(120)), PowerAction::None);
    }

    #[test]
    fn next_rung_is_reported() {
        let manager = PowerManager::new(settings());
        assert_eq!(
            manager.time_to_next_rung(Duration::from_secs(4)),
            Some(Duration::from_secs(6))
        );
        assert_eq!(manager.time_to_next_rung(Duration::from_secs(99)), None);
    }
}
