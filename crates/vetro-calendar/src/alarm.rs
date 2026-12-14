//! The alarm heap.
//!
//! Every pending alarm is pushed once with its absolute local time. The daemon
//! asks for `next_deadline()` and sleeps exactly that long, which is what keeps
//! the power daemon idle instead of polling every second.
//!
//! Alarms that came due while the machine was asleep are delivered on the first
//! `fire` after resume, as long as they are not older than `GRACE_MINUTES`.

use chrono::{Duration, NaiveDateTime};
use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

use crate::store::CalendarStore;

/// How late an alarm may be and still be shown (e.g. after suspend).
pub const GRACE_MINUTES: i64 = 180;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiredAlarm {
    pub event_id: u64,
    pub reminder_id: Option<u64>,
    pub title: String,
    pub when: NaiveDateTime,
    pub late_minutes: i64,
    pub snoozable: bool,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct Scheduled {
    when: NaiveDateTime,
    event_id: u64,
    reminder_id: Option<u64>,
    title: String,
    sequence: u64,
}

impl Ord for Scheduled {
    fn cmp(&self, other: &Self) -> Ordering {
        self.when
            .cmp(&other.when)
            .then_with(|| self.sequence.cmp(&other.sequence))
    }
}

impl PartialOrd for Scheduled {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub struct AlarmScheduler {
    heap: BinaryHeap<Reverse<Scheduled>>,
    snoozed: Vec<(NaiveDateTime, u64, Option<u64>, String)>,
    sequence: u64,
}

impl Default for AlarmScheduler {
    fn default() -> Self {
        AlarmScheduler::new()
    }
}

impl AlarmScheduler {
    pub fn new() -> AlarmScheduler {
        AlarmScheduler {
            heap: BinaryHeap::new(),
            snoozed: Vec::new(),
            sequence: 0,
        }
    }

    /// Rebuild the heap from the store, covering `horizon_days` ahead. Alarms
    /// that came due up to `GRACE_MINUTES` ago are kept so they still fire.
    pub fn rebuild(&mut self, store: &mut CalendarStore, now: NaiveDateTime, horizon_days: i64) {
        self.heap.clear();
        let from = now - Duration::minutes(GRACE_MINUTES);
        let to = now + Duration::days(horizon_days);
        // An event starting just past the horizon can still have an alarm
        // inside it when the lead is long: look ahead by the largest lead.
        let max_lead = store
            .events()
            .iter()
            .flat_map(|event| event.alarms.iter().map(|alarm| alarm.lead_min))
            .chain(store.reminders().iter().map(|reminder| reminder.lead_min))
            .max()
            .unwrap_or(0)
            .min(crate::model::MAX_LEAD_MIN);
        let lookahead_to = to + Duration::minutes(max_lead as i64);
        store.ensure_index_covers(from.date(), lookahead_to.date());

        for event in store.events() {
            if event.done {
                continue;
            }
            for (start, _end) in event.occurrences_between(from, lookahead_to) {
                for alarm in &event.alarms {
                    let when = start - Duration::minutes(alarm.lead_min as i64);
                    if when < from || when > to {
                        continue;
                    }
                    self.sequence += 1;
                    self.heap.push(Reverse(Scheduled {
                        when,
                        event_id: event.id,
                        reminder_id: None,
                        title: event.title.clone(),
                        sequence: self.sequence,
                    }));
                }
            }
        }

        for reminder in store.pending_reminders() {
            if reminder.done {
                continue;
            }
            if let Some(due) = reminder.due {
                let when = due - Duration::minutes(reminder.lead_min as i64);
                if when >= from && when <= to {
                    self.sequence += 1;
                    self.heap.push(Reverse(Scheduled {
                        when,
                        event_id: reminder.id,
                        reminder_id: Some(reminder.id),
                        title: reminder.text.clone(),
                        sequence: self.sequence,
                    }));
                }
            }
        }

        for (when, event_id, reminder_id, title) in &self.snoozed {
            if *when >= from && *when <= to {
                self.sequence += 1;
                self.heap.push(Reverse(Scheduled {
                    when: *when,
                    event_id: *event_id,
                    reminder_id: *reminder_id,
                    title: title.clone(),
                    sequence: self.sequence,
                }));
            }
        }
    }

    pub fn next_deadline(&self) -> Option<NaiveDateTime> {
        self.heap.peek().map(|Reverse(scheduled)| scheduled.when)
    }

    /// Pop everything that is due, newest last.
    pub fn fire(&mut self, now: NaiveDateTime) -> Vec<FiredAlarm> {
        let mut fired = Vec::new();
        while let Some(Reverse(scheduled)) = self.heap.peek() {
            if scheduled.when > now {
                break;
            }
            let Reverse(scheduled) = self.heap.pop().unwrap_or_else(|| {
                Reverse(Scheduled {
                    when: now,
                    event_id: 0,
                    reminder_id: None,
                    title: String::new(),
                    sequence: 0,
                })
            });
            self.snoozed
                .retain(|(when, id, _, _)| !(*when == scheduled.when && *id == scheduled.event_id));
            // After a long suspend, ancient alarms are dropped, not fired
            // in a burst: only the grace window is delivered late.
            if scheduled.when < now - Duration::minutes(GRACE_MINUTES) {
                continue;
            }
            fired.push(FiredAlarm {
                event_id: scheduled.event_id,
                reminder_id: scheduled.reminder_id,
                title: scheduled.title,
                when: scheduled.when,
                late_minutes: (now - scheduled.when).num_minutes().max(0),
                snoozable: true,
            });
        }
        fired
    }

    /// Push an alarm back by `minutes`; it will fire again from the heap.
    pub fn snooze(&mut self, alarm: &FiredAlarm, now: NaiveDateTime, minutes: i64) {
        let when = now + Duration::minutes(minutes.max(1));
        self.snoozed
            .push((when, alarm.event_id, alarm.reminder_id, alarm.title.clone()));
        self.sequence += 1;
        self.heap.push(Reverse(Scheduled {
            when,
            event_id: alarm.event_id,
            reminder_id: alarm.reminder_id,
            title: alarm.title.clone(),
            sequence: self.sequence,
        }));
    }

    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    pub fn len(&self) -> usize {
        self.heap.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Alarm, Event};
    use chrono::NaiveDate;

    fn at(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 3, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    fn store_with(hour: u32, minute: u32, lead: u32) -> CalendarStore {
        let path = std::env::temp_dir().join(format!("vetro-alarm-{hour}-{minute}-{lead}.json"));
        let _ = std::fs::remove_file(&path);
        let mut store = CalendarStore::open(path);
        let mut event = Event {
            id: 0,
            uid: String::new(),
            title: "Dentista".into(),
            notes: String::new(),
            location: String::new(),
            start: at(8, hour, minute),
            duration_min: 30,
            all_day: false,
            calendar: "Personal".into(),
            color: "#4cc2ff".into(),
            priority: 0,
            recurrence: None,
            exdates: Vec::new(),
            alarms: vec![Alarm::new(lead)],
            done: false,
            created: at(1, 8, 0),
        };
        event.id = 0;
        store.add_event(event);
        store
    }

    #[test]
    fn fires_once_at_the_lead_time() {
        let mut store = store_with(15, 0, 15);
        let mut scheduler = AlarmScheduler::new();
        // Index covers the event day.
        store.ensure_index_covers(at(8, 0, 0).date(), at(9, 0, 0).date());
        scheduler.rebuild(&mut store, at(8, 0, 0), 30);
        assert_eq!(scheduler.next_deadline(), Some(at(8, 14, 45)));
        assert!(scheduler.fire(at(8, 14, 44)).is_empty());
        let fired = scheduler.fire(at(8, 14, 46));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].title, "Dentista");
        assert!(scheduler.fire(at(8, 20, 0)).is_empty());
    }

    #[test]
    fn missed_alarms_are_delivered_after_resume() {
        let mut store = store_with(15, 0, 0);
        store.ensure_index_covers(at(8, 0, 0).date(), at(9, 0, 0).date());
        let mut scheduler = AlarmScheduler::new();
        scheduler.rebuild(&mut store, at(8, 16, 0), 30);
        let fired = scheduler.fire(at(8, 16, 0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].late_minutes, 60);
    }

    #[test]
    fn snoozing_requeues() {
        let mut store = store_with(15, 0, 0);
        store.ensure_index_covers(at(8, 0, 0).date(), at(9, 0, 0).date());
        let mut scheduler = AlarmScheduler::new();
        scheduler.rebuild(&mut store, at(8, 15, 1), 30);
        let fired = scheduler.fire(at(8, 15, 1));
        assert_eq!(fired.len(), 1);
        scheduler.snooze(&fired[0], at(8, 15, 1), 5);
        assert_eq!(scheduler.next_deadline(), Some(at(8, 15, 6)));
    }

    #[test]
    fn ancient_alarms_are_dropped_after_long_suspend() {
        let mut store = store_with(15, 0, 0);
        store.ensure_index_covers(at(8, 0, 0).date(), at(9, 0, 0).date());
        let mut scheduler = AlarmScheduler::new();
        scheduler.rebuild(&mut store, at(8, 0, 0), 30);
        // Machine wakes two days later: no burst of stale alarms.
        assert!(scheduler.fire(at(10, 15, 0)).is_empty());
    }

    #[test]
    fn long_lead_alarm_inside_horizon_is_not_missed() {
        // Event 31 days out, alarm lead 2 days: alarm fires in 29 days,
        // inside a 30-day horizon.
        let path = std::env::temp_dir().join("vetro-alarm-long-lead.json");
        let _ = std::fs::remove_file(&path);
        let mut store = CalendarStore::open(path);
        let mut event = Event {
            id: 0,
            uid: String::new(),
            title: "Volo".into(),
            notes: String::new(),
            location: String::new(),
            start: at(8, 15, 0) + Duration::days(31),
            duration_min: 30,
            all_day: false,
            calendar: "Personal".into(),
            color: "#4cc2ff".into(),
            priority: 0,
            recurrence: None,
            exdates: Vec::new(),
            alarms: vec![Alarm::new(2 * 24 * 60)],
            done: false,
            created: at(1, 8, 0),
        };
        event.id = 0;
        store.add_event(event);
        let mut scheduler = AlarmScheduler::new();
        scheduler.rebuild(&mut store, at(8, 0, 0), 30);
        assert_eq!(
            scheduler.next_deadline(),
            Some(at(8, 15, 0) + Duration::days(29))
        );
    }

    #[test]
    fn reminder_alarms_carry_reminder_id() {
        let path = std::env::temp_dir().join("vetro-alarm-reminder.json");
        let _ = std::fs::remove_file(&path);
        let mut store = CalendarStore::open(path);
        let id = store.add_reminder("Chiamare".into(), Some(at(8, 15, 0)), 10);
        let mut scheduler = AlarmScheduler::new();
        scheduler.rebuild(&mut store, at(8, 0, 0), 30);
        let fired = scheduler.fire(at(8, 14, 50));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].reminder_id, Some(id));
    }
}
