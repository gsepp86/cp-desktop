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

impl Event {
    pub fn end(&self) -> NaiveDateTime {
        self.start + chrono::Duration::minutes(self.duration_min as i64)
    }

    /// How many occurrences to generate at most, protecting against a
    /// hand-written rule with `INTERVAL=0`.
    pub fn occurrences_between(
        &self,
        from: NaiveDateTime,
        to: NaiveDateTime,
    ) -> Vec<(NaiveDateTime, NaiveDateTime)> {
        let duration = chrono::Duration::minutes(self.duration_min as i64);
        match &self.recurrence {
            None => {
                if self.start >= from && self.start <= to {
                    vec![(self.start, self.start + duration)]
                } else if self.start < from && self.end() > from {
                    // Ongoing event starting before the window.
                    vec![(self.start, self.start + duration)]
                } else {
                    Vec::new()
                }
            }
            Some(rule) => rule
                .occurrences(self.start, from, to)
                .into_iter()
                .map(|start| (start, start + duration))
                .collect(),
        }
    }

    /// Cheap check used by the day index.
    pub fn touches_day(&self, day: NaiveDate) -> bool {
        let day_start = day.and_hms_opt(0, 0, 0).unwrap_or_default();
        let day_end = day_start + chrono::Duration::days(1);
        !self.occurrences_between(day_start, day_end - chrono::Duration::seconds(1)).is_empty()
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
}
