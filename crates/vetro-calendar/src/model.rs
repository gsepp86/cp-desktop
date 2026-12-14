//! Event, reminder and occurrence types, plus their storage form.

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

use crate::recur::Recurrence;

/// An alarm fires `lead_min` minutes before the event starts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Alarm {
    pub lead_min: u32,
    pub sound: bool,
}

impl Alarm {
    pub fn new(lead_min: u32) -> Alarm {
        Alarm {
            lead_min,
            sound: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: u64,
    /// iCalendar UID, when imported; used to dedupe re-imports.
    #[serde(default)]
    pub uid: String,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub location: String,
    pub start: NaiveDateTime,
    #[serde(default = "default_duration")]
    pub duration_min: u32,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default = "default_calendar")]
    pub calendar: String,
    #[serde(default = "default_color")]
    pub color: String,
    /// 0 = normal, 1 = important, 2 = urgent.
    #[serde(default)]
    pub priority: u8,
    #[serde(default)]
    pub recurrence: Option<Recurrence>,
    /// Excluded occurrence starts (`EXDATE`).
    #[serde(default)]
    pub exdates: Vec<NaiveDateTime>,
    #[serde(default)]
    pub alarms: Vec<Alarm>,
    #[serde(default)]
    pub done: bool,
    pub created: NaiveDateTime,
}

fn default_duration() -> u32 {
    30
}

fn default_calendar() -> String {
    "Personal".to_string()
}

fn default_color() -> String {
    "#4cc2ff".to_string()
}

/// Longest event we materialise: a year. Anything longer in a hand-edited
/// or imported file is clamped instead of exploding the day index.
pub const MAX_DURATION_MIN: u32 = 366 * 24 * 60;
/// Longest alarm lead: 90 days.
pub const MAX_LEAD_MIN: u32 = 90 * 24 * 60;

impl Event {
    /// Clamp fields that arrive from disk/import to sane ranges.
    pub fn sanitize(&mut self) {
        self.duration_min = self.duration_min.min(MAX_DURATION_MIN);
        self.priority = self.priority.min(2);
        for alarm in &mut self.alarms {
            alarm.lead_min = alarm.lead_min.min(MAX_LEAD_MIN);
        }
        if let Some(rule) = &mut self.recurrence {
            rule.interval = rule.interval.clamp(1, 1000);
            rule.by_day.retain(|day| *day <= 6);
            rule.by_day.sort_unstable();
            rule.by_day.dedup();
            if let Some(count) = rule.count {
                rule.count = Some(count.min(100_000));
            }
        }
        self.exdates.truncate(1000);
    }

    pub fn end(&self) -> NaiveDateTime {
        let minutes = self.duration_min.min(MAX_DURATION_MIN) as i64;
        self.start
            .checked_add_signed(chrono::Duration::minutes(minutes))
            .unwrap_or(self.start)
    }

    fn is_excluded(&self, start: NaiveDateTime) -> bool {
        self.exdates
            .iter()
            .any(|excluded| *excluded == start || (self.all_day && excluded.date() == start.date()))
    }

    /// Occurrences overlapping `[from, to]`, including ones that started
    /// before the window and are still running (multi-day events must show
    /// on their later days, recurring or not).
    pub fn occurrences_between(
        &self,
        from: NaiveDateTime,
        to: NaiveDateTime,
    ) -> Vec<(NaiveDateTime, NaiveDateTime)> {
        let duration = chrono::Duration::minutes(self.duration_min.min(MAX_DURATION_MIN) as i64);
        let starts: Vec<NaiveDateTime> = match &self.recurrence {
            None => {
                if self.start <= to && self.end() > from {
                    vec![self.start]
                } else {
                    Vec::new()
                }
            }
            Some(rule) => {
                // Look back one duration so an occurrence that started
                // before `from` but is still running is included.
                let lookback = from.checked_sub_signed(duration).unwrap_or(from);
                rule.occurrences(self.start, lookback, to)
                    .into_iter()
                    .filter(|start| {
                        *start <= to
                            && start
                                .checked_add_signed(duration)
                                .map(|end| end > from)
                                .unwrap_or(false)
                    })
                    .collect()
            }
        };
        starts
            .into_iter()
            .filter(|start| !self.is_excluded(*start))
            .map(|start| {
                let end = start.checked_add_signed(duration).unwrap_or(start);
                (start, end)
            })
            .collect()
    }

    /// Cheap check used by the day index.
    pub fn touches_day(&self, day: NaiveDate) -> bool {
        let day_start = day.and_hms_opt(0, 0, 0).unwrap_or_default();
        let day_end = day_start + chrono::Duration::days(1);
        !self
            .occurrences_between(day_start, day_end - chrono::Duration::seconds(1))
            .is_empty()
    }
}

/// One materialised occurrence, ready for the UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Occurrence {
    pub event_id: u64,
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
    pub color: String,
    pub priority: u8,
    pub done: bool,
    pub location: String,
}

impl Occurrence {
    pub fn from_event(event: &Event, start: NaiveDateTime, end: NaiveDateTime) -> Occurrence {
        Occurrence {
            event_id: event.id,
            title: event.title.clone(),
            start,
            end,
            all_day: event.all_day,
            color: event.color.clone(),
            priority: event.priority,
            done: event.done,
            location: event.location.clone(),
        }
    }

    pub fn minutes(&self) -> i64 {
        (self.end - self.start).num_minutes().max(0)
    }
}

/// A reminder is a note with an optional due time; it never blocks a slot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reminder {
    pub id: u64,
    pub text: String,
    pub due: Option<NaiveDateTime>,
    pub done: bool,
    #[serde(default)]
    pub lead_min: u32,
    #[serde(default)]
    pub priority: u8,
    pub created: NaiveDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recur::Frequency;

    fn dt(day: u32, hour: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 3, day)
            .unwrap()
            .and_hms_opt(hour, 0, 0)
            .unwrap()
    }

    fn event(start: NaiveDateTime, recurrence: Option<Recurrence>) -> Event {
        Event {
            id: 1,
            uid: String::new(),
            title: "x".into(),
            notes: String::new(),
            location: String::new(),
            start,
            duration_min: 60,
            all_day: false,
            calendar: default_calendar(),
            color: default_color(),
            priority: 0,
            recurrence,
            exdates: Vec::new(),
            alarms: vec![Alarm::new(10)],
            done: false,
            created: start,
        }
    }

    #[test]
    fn single_event_is_inside_its_window() {
        let e = event(dt(10, 9), None);
        assert_eq!(e.occurrences_between(dt(10, 0), dt(11, 0)).len(), 1);
        assert!(e.occurrences_between(dt(12, 0), dt(13, 0)).is_empty());
        assert_eq!(e.end(), dt(10, 10));
    }

    #[test]
    fn weekly_rule_materialises_each_week() {
        let rule = Recurrence {
            freq: Frequency::Weekly,
            interval: 1,
            by_day: vec![],
            count: None,
            until: None,
        };
        let e = event(dt(2, 9), Some(rule));
        // Two weeks later, same weekday.
        let occurrences = e.occurrences_between(dt(2, 0), dt(17, 23));
        assert_eq!(occurrences.len(), 3);
    }

    #[test]
    fn ongoing_event_shows_on_its_start_day() {
        let mut e = event(dt(10, 23), None);
        e.duration_min = 240;
        assert!(e.touches_day(NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()));
    }

    #[test]
    fn recurring_multiday_shows_on_later_days() {
        // Weekly 3-day event starting Monday: visible Wednesday too.
        let mut e = event(
            dt(2, 9),
            Some(Recurrence {
                freq: Frequency::Weekly,
                interval: 1,
                by_day: vec![],
                count: None,
                until: None,
            }),
        );
        e.duration_min = 3 * 24 * 60;
        assert!(e.touches_day(NaiveDate::from_ymd_opt(2026, 3, 4).unwrap()));
        assert!(e.touches_day(NaiveDate::from_ymd_opt(2026, 3, 11).unwrap()));
        assert!(!e.touches_day(NaiveDate::from_ymd_opt(2026, 3, 6).unwrap()));
    }

    #[test]
    fn sanitize_caps_huge_values() {
        let mut e = event(dt(10, 9), None);
        e.duration_min = u32::MAX;
        e.alarms[0].lead_min = u32::MAX;
        e.sanitize();
        assert_eq!(e.duration_min, MAX_DURATION_MIN);
        assert_eq!(e.alarms[0].lead_min, MAX_LEAD_MIN);
        let _ = e.end(); // must not panic
    }
}
