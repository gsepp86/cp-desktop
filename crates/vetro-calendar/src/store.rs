//! The event file: one JSON document, an atomic save, and a day index that is
//! rebuilt whenever the contents change.

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime};use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::model::{Event, Occurrence, Reminder};
use crate::nlp::QuickAdd;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Document {
    #[serde(default = "version")]
    version: u32,
    #[serde(default)]
    events: Vec<Event>,
    #[serde(default)]
    reminders: Vec<Reminder>,
    #[serde(default)]
    next_id: u64,
}

fn version() -> u32 {
    1
}

pub struct CalendarStore {
    path: PathBuf,
    document: Document,
    /// Days covered by the index, relative to the day the index was built.
    index_from: NaiveDate,
    index_to: NaiveDate,
    index: BTreeMap<NaiveDate, Vec<Occurrence>>,
    dirty: bool,
}

impl CalendarStore {
    pub fn path() -> PathBuf {
        vetro_core::state_dir().join("calendar.json")
    }

    pub fn open(path: impl AsRef<Path>) -> CalendarStore {
        let path = path.as_ref().to_path_buf();
        let document = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| Document {
                version: version(),
                events: Vec::new(),
                reminders: Vec::new(),
                next_id: 1,
            }),
            Err(_) => Document {
                version: version(),
                events: Vec::new(),
                reminders: Vec::new(),
                next_id: 1,
            },
        };
        let today = Local::now().date_naive();
        let mut store = CalendarStore {
            path,
            document,
            index_from: today,
            index_to: today,
            index: BTreeMap::new(),
            dirty: false,
        };
        store.reindex_between(today - Duration::days(7), today + Duration::days(400));
        store
    }

    pub fn open_default() -> CalendarStore {
        CalendarStore::open(CalendarStore::path())
    }

    pub fn path_ref(&self) -> &Path {
        &self.path
    }

    pub fn events(&self) -> &[Event] {
        &self.document.events
    }

    pub fn reminders(&self) -> &[Reminder] {
        &self.document.reminders
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    pub fn save(&mut self) -> std::io::Result<()> {
        let text = serde_json::to_vec_pretty(&self.document).unwrap_or_default();
        vetro_core::write_atomic(&self.path, &text)?;
        self.dirty = false;
        Ok(())
    }

    pub fn save_if_dirty(&mut self) {
        if self.dirty {
            let _ = self.save();
        }
    }

    /// Rebuild the day index for the range the UI will look at.
    pub fn reindex_between(&mut self, from: NaiveDate, to: NaiveDate) {
        self.index_from = from;
        self.index_to = to;
        self.index.clear();
        let window_start = from.and_hms_opt(0, 0, 0).unwrap_or_default();
        let window_end = to.and_hms_opt(23, 59, 59).unwrap_or_default();
        for event in &self.document.events {
            for (start, end) in event.occurrences_between(window_start, window_end) {
                let occurrence = Occurrence::from_event(event, start, end);
                // Multi-day events land on every day they touch.
                let first = start.date();
                let last = (end - Duration::seconds(1)).date().max(first);
                let mut day = first;
                while day <= last {
                    self.index.entry(day).or_default().push(occurrence.clone());
                    match day.succ_opt() {
                        Some(next) => day = next,
                        None => break,
                    }
                }
            }
        }
        for occurrences in self.index.values_mut() {
            occurrences.sort_by(|a, b| {
                a.all_day
                    .cmp(&b.all_day)
                    .reverse()
                    .then_with(|| a.start.cmp(&b.start))
                    .then_with(|| a.title.cmp(&b.title))
            });
        }
    }

    pub fn ensure_index_covers(&mut self, from: NaiveDate, to: NaiveDate) {
        if from < self.index_from || to > self.index_to {
            let from = from.min(self.index_from);
            let to = to.max(self.index_to);
            self.reindex_between(from, to);
        }
    }

    pub fn occurrences_on(&self, day: NaiveDate) -> &[Occurrence] {
        self.index.get(&day).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Every occurrence in `[from, to]`, in chronological order.
    pub fn range(&mut self, from: NaiveDate, to: NaiveDate) -> Vec<Occurrence> {
        self.ensure_index_covers(from, to);
        let mut out = Vec::new();
        let mut day = from;
        while day <= to {
            out.extend(self.occurrences_on(day).iter().cloned());
            match day.succ_opt() {
                Some(next) => day = next,
                None => break,
            }
        }
        out.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.title.cmp(&b.title)));
        out.dedup_by(|a, b| a.event_id == b.event_id && a.start == b.start);
        out
    }

    /// How busy each day is, for the month heat map.
    pub fn density(&mut self, from: NaiveDate, to: NaiveDate) -> BTreeMap<NaiveDate, usize> {
        self.ensure_index_covers(from, to);
        let mut out = BTreeMap::new();
        let mut day = from;
        while day <= to {
            let count = self.occurrences_on(day).len();
            if count > 0 {
                out.insert(day, count);
            }
            match day.succ_opt() {
                Some(next) => day = next,
                None => break,
            }
        }
        out
    }

    /// Full-text match over event titles, notes, locations and reminders.
    pub fn search(&self, query: &str) -> (Vec<Event>, Vec<Reminder>) {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let events = self
            .document
            .events
            .iter()
            .filter(|event| {
                event.title.to_lowercase().contains(&needle)
                    || event.notes.to_lowercase().contains(&needle)
                    || event.location.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect();
        let reminders = self
            .document
            .reminders
            .iter()
            .filter(|reminder| reminder.text.to_lowercase().contains(&needle))
            .cloned()
            .collect();
        (events, reminders)
    }

    fn next_id(&mut self) -> u64 {
        let id = self.document.next_id.max(1);
        self.document.next_id = id + 1;
        id
    }

    pub fn add_event(&mut self, event: Event) -> u64 {
        let mut event = event;
        if event.id == 0 {
            event.id = self.next_id();
        } else {
            self.document.next_id = self.document.next_id.max(event.id + 1);
        }
        let id = event.id;
        self.document.events.push(event);
        self.touch();
        self.refresh_index();
        id
    }

    /// Turn a parsed quick-add line into an event.
    pub fn add_from_quick_add(&mut self, quick: &QuickAdd, now: NaiveDateTime, default_reminder: u32) -> Option<u64> {
        let start = quick.start?;
        let duration = quick
            .duration_min
            .unwrap_or(if quick.all_day { 24 * 60 } else { 30 });
        let lead = quick.lead_min.unwrap_or(default_reminder);
        let event = Event {
            id: 0,
            title: quick.title.clone(),
            notes: String::new(),
            location: String::new(),
            start,
            duration_min: duration,
            all_day: quick.all_day,
            calendar: "Personal".into(),
            color: "#4cc2ff".into(),
            priority: quick.priority,
            recurrence: quick.recurrence.clone(),
            alarms: if lead > 0 { vec![crate::model::Alarm::new(lead)] } else { Vec::new() },
            done: false,
            created: now,
        };
        Some(self.add_event(event))
    }

    pub fn update_event(&mut self, event: Event) {
        if let Some(slot) = self
            .document
            .events
            .iter_mut()
            .find(|stored| stored.id == event.id)
        {
            *slot = event;
            self.touch();
            self.refresh_index();
        }
    }

    pub fn remove_event(&mut self, id: u64) -> bool {
        let before = self.document.events.len();
        self.document.events.retain(|event| event.id != id);
        let removed = before != self.document.events.len();
        if removed {
            self.touch();
            self.refresh_index();
        }
        removed
    }

    pub fn toggle_done(&mut self, id: u64) {
        if let Some(event) = self
            .document
            .events
            .iter_mut()
            .find(|event| event.id == id)
        {
            event.done = !event.done;
            self.touch();
            self.refresh_index();
        }
    }

    pub fn event(&self, id: u64) -> Option<&Event> {
        self.document.events.iter().find(|event| event.id == id)
    }

    pub fn add_reminder(&mut self, text: String, due: Option<NaiveDateTime>, lead_min: u32) -> u64 {
        let id = self.next_id();
        let created = Local::now().naive_local();
        self.document.reminders.push(Reminder {
            id,
            text,
            due,
            done: false,
            lead_min,
            priority: 0,
            created,
        });
        self.touch();
        id
    }

    pub fn complete_reminder(&mut self, id: u64) {
        if let Some(reminder) = self
            .document
            .reminders
            .iter_mut()
            .find(|reminder| reminder.id == id)
        {
            reminder.done = !reminder.done;
            self.touch();
        }
    }

    pub fn remove_reminder(&mut self, id: u64) -> bool {
        let before = self.document.reminders.len();
        self.document.reminders.retain(|reminder| reminder.id != id);
        let removed = before != self.document.reminders.len();
        if removed {
            self.touch();
        }
        removed
    }

    pub fn pending_reminders(&self) -> Vec<Reminder> {
        let mut out: Vec<Reminder> = self
            .document
            .reminders
            .iter()
            .filter(|reminder| !reminder.done)
            .cloned()
            .collect();
        out.sort_by(|a, b| match (a.due, b.due) {
            (Some(a_due), Some(b_due)) => a_due.cmp(&b_due),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.created.cmp(&b.created),
        });
        out
    }

    fn refresh_index(&mut self) {
        self.reindex_between(self.index_from, self.index_to);
    }

    /// Today's date according to the local clock.
    pub fn today(&self) -> NaiveDate {
        Local::now().date_naive()
    }

    /// Used by the UI to know how many days the index already holds.
    pub fn indexed_range(&self) -> (NaiveDate, NaiveDate) {
        (self.index_from, self.index_to)
    }

    /// Import an iCalendar `VEVENT` block (the subset the quick-add parser can
    /// produce: DTSTART, SUMMARY, RRULE).
    pub fn import_ics(&mut self, text: &str) -> usize {
        let mut imported = 0;
        for block in text.split("BEGIN:VEVENT").skip(1) {
            let block = block.split("END:VEVENT").next().unwrap_or("");
            let value = |key: &str| -> Option<String> {
                block
                    .lines()
                    .find(|line| line.starts_with(&format!("{key}")) )
                    .and_then(|line| line.split_once(':').map(|(_, v)| v.trim().to_string()))
            };
            let Some(summary) = value("SUMMARY") else {
                continue;
            };
            let Some(start_text) = value("DTSTART") else {
                continue;
            };
            let start = start_text
                .parse::<NaiveDateTime>()
                .ok()
                // The iCalendar form: 20260401T090000 (always floating local).
                .or_else(|| NaiveDateTime::parse_from_str(&start_text, "%Y%m%dT%H%M%S").ok())
                .or_else(|| {
                    chrono::NaiveDate::parse_from_str(&start_text, "%Y%m%d")
                        .ok()
                        .and_then(|date| date.and_hms_opt(9, 0, 0))
                });
            let Some(start) = start else { continue };
            let recurrence = value("RRULE").and_then(|rule| parse_rrule(&rule));
            let event = Event {
                id: 0,
                title: summary,
                notes: String::new(),
                location: value("LOCATION").unwrap_or_default(),
                start,
                duration_min: 30,
                all_day: start_text.len() == 8,
                calendar: "Imported".into(),
                color: "#7c9cff".into(),
                priority: 0,
                recurrence,
                alarms: vec![crate::model::Alarm::new(10)],
                done: false,
                created: Local::now().naive_local(),
            };
            self.add_event(event);
            imported += 1;
        }
        imported
    }
}

fn parse_rrule(text: &str) -> Option<crate::recur::Recurrence> {
    use crate::recur::Frequency;
    let mut freq = None;
    let mut interval = 1;
    let mut by_day = Vec::new();
    let mut count = None;
    let mut until = None;
    for part in text.split(';') {
        let mut kv = part.splitn(2, '=');
        let key = kv.next()?.to_ascii_uppercase();
        let value = kv.next().unwrap_or("");
        match key.as_str() {
            "FREQ" => freq = Frequency::parse(value),
            "INTERVAL" => interval = value.parse().unwrap_or(1),
            "BYDAY" => {
                for day in value.split(',') {
                    by_day.push(match day.trim().to_ascii_uppercase().as_str() {
                        "MO" => 0,
                        "TU" => 1,
                        "WE" => 2,
                        "TH" => 3,
                        "FR" => 4,
                        "SA" => 5,
                        "SU" => 6,
                        _ => continue,
                    });
                }
            }
            "COUNT" => count = value.parse().ok(),
            "UNTIL" => {
                until = chrono::NaiveDate::parse_from_str(&value[..value.len().min(8)], "%Y%m%d").ok()
            }
            _ => {}
        }
    }
    let mut rule = match freq? {
        Frequency::Daily => crate::recur::Recurrence::daily(),
        Frequency::Weekly => crate::recur::Recurrence::weekly(),
        Frequency::Monthly => crate::recur::Recurrence::monthly(),
        Frequency::Yearly => crate::recur::Recurrence::yearly(),
    }
    .every(interval);
    rule.by_day = by_day;
    rule.count = count;
    rule.until = until;
    Some(rule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Alarm;

    fn temp_store(name: &str) -> CalendarStore {
        let path = std::env::temp_dir().join(format!("vetro-test-{name}.json"));
        let _ = std::fs::remove_file(&path);
        CalendarStore::open(path)
    }

    fn event(start: NaiveDateTime, title: &str) -> Event {
        Event {
            id: 0,
            title: title.into(),
            notes: String::new(),
            location: String::new(),
            start,
            duration_min: 60,
            all_day: false,
            calendar: "Personal".into(),
            color: "#4cc2ff".into(),
            priority: 0,
            recurrence: None,
            alarms: vec![Alarm::new(10)],
            done: false,
            created: start,
        }
    }

    #[test]
    fn add_and_query_by_day() {
        let mut store = temp_store("add-query");
        let day = store.today() + Duration::days(1);
        let start = day.and_hms_opt(15, 0, 0).unwrap();
        let id = store.add_event(event(start, "Dentista"));
        assert!(id > 0);
        assert_eq!(store.occurrences_on(day).len(), 1);
        assert_eq!(store.occurrences_on(day)[0].title, "Dentista");
        assert!(store.occurrences_on(day + Duration::days(1)).is_empty());
    }

    #[test]
    fn saving_and_reloading_keeps_events() {
        let mut store = temp_store("persist");
        let day = store.today();
        store.add_event(event(day.and_hms_opt(9, 0, 0).unwrap(), "Standup"));
        store.save().expect("save");
        let path = store.path_ref().to_path_buf();
        let reloaded = CalendarStore::open(path);
        assert_eq!(reloaded.events().len(), 1);
        assert_eq!(reloaded.events()[0].title, "Standup");
        let _ = std::fs::remove_file(reloaded.path_ref());
    }

    #[test]
    fn density_counts_events_per_day() {
        let mut store = temp_store("density");
        let day = store.today();
        for hour in [9, 11, 15] {
            store.add_event(event(day.and_hms_opt(hour, 0, 0).unwrap(), "x"));
        }
        let map = store.density(day, day);
        assert_eq!(map.get(&day).copied(), Some(3));
    }

    #[test]
    fn ics_import() {
        let mut store = temp_store("ics");
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Team sync\nDTSTART:20260401T090000\nRRULE:FREQ=WEEKLY;BYDAY=WE\nEND:VEVENT\nEND:VCALENDAR\n";
        assert_eq!(store.import_ics(ics), 1);
        let event = &store.events()[0];
        assert_eq!(event.title, "Team sync");
        let rule = event.recurrence.as_ref().unwrap();
        assert_eq!(rule.by_day, vec![2]);
    }
}
