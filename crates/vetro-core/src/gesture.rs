//! Trackpad gesture recognition, tuned to feel like Windows 11:
//!
//! | gesture                   | action                |
//! |---------------------------|-----------------------|
//! | 3 fingers up              | task view             |
//! | 3 fingers down            | show desktop          |
//! | 3 fingers left / right    | previous / next app   |
//! | 4 fingers left / right    | switch virtual desktop|
//! | 3 finger tap              | search                |
//!
//! The recogniser is pure: feed it pointer samples, get gestures out. That keeps
//! it unit-testable and independent of whether the events come from XInput2 or
//! from a compositor's gesture protocol.

use crate::config::GestureSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureAction {
    TaskView,
    ShowDesktop,
    NextApp,
    PrevApp,
    NextWorkspace,
    PrevWorkspace,
    ToggleStart,
    Search,
    Widgets,
    OpenCalendar,
    OpenSettings,
    Lock,
    Screensaver,
    Nothing,
}

impl GestureAction {
    pub const ALL: [GestureAction; 13] = [
        GestureAction::TaskView,
        GestureAction::ShowDesktop,
        GestureAction::NextApp,
        GestureAction::PrevApp,
        GestureAction::NextWorkspace,
        GestureAction::PrevWorkspace,
        GestureAction::ToggleStart,
        GestureAction::Search,
        GestureAction::Widgets,
        GestureAction::OpenCalendar,
        GestureAction::OpenSettings,
        GestureAction::Lock,
        GestureAction::Screensaver,
    ];

    /// Stable id used in `config.toml`.
    pub fn id(self) -> &'static str {
        match self {
            GestureAction::TaskView => "task-view",
            GestureAction::ShowDesktop => "show-desktop",
            GestureAction::NextApp => "switch-app-next",
            GestureAction::PrevApp => "switch-app-prev",
            GestureAction::NextWorkspace => "switch-desktop-next",
            GestureAction::PrevWorkspace => "switch-desktop-prev",
            GestureAction::ToggleStart => "start-menu",
            GestureAction::Search => "search",
            GestureAction::Widgets => "widgets",
            GestureAction::OpenCalendar => "calendar",
            GestureAction::OpenSettings => "settings",
            GestureAction::Lock => "lock",
            GestureAction::Screensaver => "screensaver",
            GestureAction::Nothing => "nothing",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GestureAction::TaskView => "Task view",
            GestureAction::ShowDesktop => "Show desktop",
            GestureAction::NextApp => "Next app",
            GestureAction::PrevApp => "Previous app",
            GestureAction::NextWorkspace => "Next desktop",
            GestureAction::PrevWorkspace => "Previous desktop",
            GestureAction::ToggleStart => "Start menu",
            GestureAction::Search => "Search",
            GestureAction::Widgets => "Widgets",
            GestureAction::OpenCalendar => "Calendar",
            GestureAction::OpenSettings => "Settings",
            GestureAction::Lock => "Lock session",
            GestureAction::Screensaver => "Screensaver",
            GestureAction::Nothing => "Do nothing",
        }
    }

    pub fn from_id(id: &str) -> GestureAction {
        GestureAction::ALL
            .iter()
            .copied()
            .find(|action| action.id() == id)
            .unwrap_or(GestureAction::Nothing)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPhase {
    Began,
    Moved,
    Ended,
    Cancelled,
}

#[derive(Debug, Clone, Copy)]
pub struct TouchSample {
    /// Milliseconds since the gesture engine started.
    pub t_ms: u64,
    pub x: f32,
    pub y: f32,
    /// How many fingers are down right now.
    pub fingers: u8,
    pub phase: TouchPhase,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GestureEvent {
    pub fingers: u8,
    pub direction: Direction,
    pub distance: f32,
    pub velocity: f32,
}

/// Accumulates a single gesture from pointer samples.
#[derive(Debug)]
pub struct GestureRecognizer {
    threshold: f32,
    min_velocity: f32,
    start: Option<(f32, f32, u64)>,
    last: (f32, f32, u64),
    fingers: u8,
    max_fingers: u8,
    travelled: f32,
    cancelled: bool,
}

impl GestureRecognizer {
    pub fn new(settings: &GestureSettings) -> Self {
        Self {
            threshold: settings.threshold_px.max(8.0),
            min_velocity: settings.velocity_px_ms.max(0.01),
            start: None,
            last: (0.0, 0.0, 0),
            fingers: 0,
            max_fingers: 0,
            travelled: 0.0,
            cancelled: false,
        }
    }

    pub fn reset(&mut self) {
        self.start = None;
        self.fingers = 0;
        self.max_fingers = 0;
        self.travelled = 0.0;
        self.cancelled = false;
    }

    /// Feed one sample. Returns a gesture once per completed swipe.
    pub fn feed(&mut self, sample: TouchSample) -> Option<GestureEvent> {
        match sample.phase {
            TouchPhase::Began => {
                self.start = Some((sample.x, sample.y, sample.t_ms));
                self.last = (sample.x, sample.y, sample.t_ms);
                self.fingers = sample.fingers.max(1);
                self.max_fingers = self.fingers;
                self.travelled = 0.0;
                self.cancelled = false;
                None
            }
            TouchPhase::Moved => {
                let Some(start) = self.start else {
                    return None;
                };
                self.fingers = sample.fingers.max(1);
                self.max_fingers = self.max_fingers.max(self.fingers);
                let dx = sample.x - self.last.0;
                let dy = sample.y - self.last.1;
                self.travelled += (dx * dx + dy * dy).sqrt();
                self.last = (sample.x, sample.y, sample.t_ms);
                let (x0, y0, t0) = start;
                let total_x = sample.x - x0;
                let total_y = sample.y - y0;
                let distance = (total_x * total_x + total_y * total_y).sqrt();
                if distance < self.threshold {
                    return None;
                }
                let elapsed = sample.t_ms.saturating_sub(t0).max(1) as f32;
                let velocity = distance / elapsed;
                if velocity < self.min_velocity {
                    return None;
                }
                // A swipe is horizontal when it is clearly wider than tall, so a
                // slightly diagonal three-finger swipe still changes app instead
                // of opening task view.
                let horizontal = total_x.abs() > total_y.abs() * 1.2;
                let direction = if horizontal {
                    if total_x > 0.0 {
                        Direction::Right
                    } else {
                        Direction::Left
                    }
                } else if total_y > 0.0 {
                    Direction::Down
                } else {
                    Direction::Up
                };
                let event = GestureEvent {
                    fingers: self.max_fingers,
                    direction,
                    distance,
                    velocity,
                };
                // One gesture per touch sequence: keep the start point so the
                // rest of the motion does not re-trigger.
                self.start = None;
                self.cancelled = true;
                Some(event)
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let tap = sample.phase == TouchPhase::Ended
                    && !self.cancelled
                    && self.travelled < 12.0
                    && self.max_fingers >= 3;
                let fingers = self.max_fingers;
                self.reset();
                if tap {
                    Some(GestureEvent {
                        fingers,
                        direction: Direction::Down,
                        distance: 0.0,
                        velocity: 0.0,
                    })
                } else {
                    None
                }
            }
        }
    }
}

/// A three-finger tap arrives as a zero-distance event; everything else is a
/// directional swipe. Bindings come from `config.toml`.
pub fn action_for(settings: &GestureSettings, event: &GestureEvent) -> GestureAction {
    if !settings.enabled {
        return GestureAction::Nothing;
    }
    let slot = if event.distance < 1.0 {
        if event.fingers >= 3 {
            Some("tap-three")
        } else {
            None
        }
    } else if event.fingers >= 4 {
        match event.direction {
            Direction::Left => Some("four-finger-left"),
            Direction::Right => Some("four-finger-right"),
            Direction::Up | Direction::Down => None,
        }
    } else {
        match event.direction {
            Direction::Up => Some("swipe-up"),
            Direction::Down => Some("swipe-down"),
            Direction::Left => Some("swipe-left"),
            Direction::Right => Some("swipe-right"),
        }
    };
    slot.map(|slot| GestureAction::from_id(settings.binding(slot)))
        .unwrap_or(GestureAction::Nothing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GestureSettings;

    fn settings() -> GestureSettings {
        GestureSettings::default()
    }

    #[test]
    fn three_fingers_up_is_task_view() {
        let cfg = settings();
        let mut rec = GestureRecognizer::new(&cfg);
        assert!(rec
            .feed(TouchSample {
                t_ms: 0,
                x: 500.0,
                y: 800.0,
                fingers: 3,
                phase: TouchPhase::Began
            })
            .is_none());
        let event = rec
            .feed(TouchSample {
                t_ms: 40,
                x: 500.0,
                y: 700.0,
                fingers: 3,
                phase: TouchPhase::Moved,
            })
            .expect("swipe up");
        assert_eq!(event.direction, Direction::Up);
        assert_eq!(action_for(&cfg, &event), GestureAction::TaskView);
    }

    #[test]
    fn three_fingers_right_is_previous_app() {
        // Fingers moving right drag the workspace back, so it is the previous
        // app, exactly like the Windows 11 gesture.
        let cfg = settings();
        let mut rec = GestureRecognizer::new(&cfg);
        rec.feed(TouchSample {
            t_ms: 0,
            x: 100.0,
            y: 500.0,
            fingers: 3,
            phase: TouchPhase::Began,
        });
        let event = rec
            .feed(TouchSample {
                t_ms: 30,
                x: 220.0,
                y: 505.0,
                fingers: 3,
                phase: TouchPhase::Moved,
            })
            .unwrap();
        assert_eq!(event.direction, Direction::Right);
        assert_eq!(action_for(&cfg, &event), GestureAction::PrevApp);
    }

    #[test]
    fn three_fingers_left_is_next_app() {
        let cfg = settings();
        let mut rec = GestureRecognizer::new(&cfg);
        rec.feed(TouchSample {
            t_ms: 0,
            x: 400.0,
            y: 500.0,
            fingers: 3,
            phase: TouchPhase::Began,
        });
        let event = rec
            .feed(TouchSample {
                t_ms: 30,
                x: 280.0,
                y: 502.0,
                fingers: 3,
                phase: TouchPhase::Moved,
            })
            .unwrap();
        assert_eq!(event.direction, Direction::Left);
        assert_eq!(action_for(&cfg, &event), GestureAction::NextApp);
    }

    #[test]
    fn four_fingers_switch_desktop() {
        let cfg = settings();
        let mut rec = GestureRecognizer::new(&cfg);
        rec.feed(TouchSample {
            t_ms: 0,
            x: 600.0,
            y: 400.0,
            fingers: 4,
            phase: TouchPhase::Began,
        });
        let event = rec
            .feed(TouchSample {
                t_ms: 35,
                x: 480.0,
                y: 402.0,
                fingers: 4,
                phase: TouchPhase::Moved,
            })
            .unwrap();
        assert_eq!(action_for(&cfg, &event), GestureAction::NextWorkspace);
    }

    #[test]
    fn slow_drag_is_not_a_gesture() {
        let cfg = settings();
        let mut rec = GestureRecognizer::new(&cfg);
        rec.feed(TouchSample {
            t_ms: 0,
            x: 0.0,
            y: 0.0,
            fingers: 3,
            phase: TouchPhase::Began,
        });
        assert!(rec
            .feed(TouchSample {
                t_ms: 3000,
                x: 3.0,
                y: 60.0,
                fingers: 3,
                phase: TouchPhase::Moved
            })
            .is_none());
    }

    #[test]
    fn tap_needs_three_fingers() {
        let cfg = settings();
        let mut rec = GestureRecognizer::new(&cfg);
        rec.feed(TouchSample {
            t_ms: 0,
            x: 10.0,
            y: 10.0,
            fingers: 2,
            phase: TouchPhase::Began,
        });
        assert!(rec
            .feed(TouchSample {
                t_ms: 30,
                x: 10.0,
                y: 10.0,
                fingers: 2,
                phase: TouchPhase::Ended
            })
            .is_none());
    }
}
