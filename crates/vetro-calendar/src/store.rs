//! The event file: one JSON document, an atomic save, and a day index that is
//! rebuilt whenever the contents change.

use chrono::{Duration, Local, NaiveDate, NaiveDateTime, TimeZone};
use std::collections::BTreeMap;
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
    /// Saving is blocked: the on-disk file could not be backed up, or it was
    /// written by a newer format version. Never overwrite it.
    save_blocked: bool,
}

impl CalendarStore {
    pub fn path() -> PathBuf {
        vetro_core::state_dir().join("calendar.json")
    }

    pub fn open(path: impl AsRef<Path>) -> CalendarStore {
        let path = path.as_ref().to_path_buf();
        let (mut document, save_blocked) = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Document>(&text) {
                Ok(document) if document.version <= version() => (document, false),
                Ok(_newer) => {
                    // Written by a newer CP-Desktop: do not downgrade it to
                    // an empty document on the next save.
                    (Document::default(), true)
                }
                Err(_) => {
                    // Corrupt: keep the original aside, then start fresh.
                    // If even the rename fails, block saving entirely.
                    match vetro_core::backup_broken_file(&path) {
                        Ok(_) => (Document::default(), false),
                        Err(_) => (Document::default(), true),
                    }
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (Document::default(), false),
            Err(_) => (Document::default(), true),
        };
        if document.version == 0 {
            document.version = version();
        }
        validate_document(&mut document);
        let today = Local::now().date_naive();
        let mut store = CalendarStore {
            path,
            document,
            index_from: today,
            index_to: today,
            index: BTreeMap::new(),
            dirty: false,
            save_blocked,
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
        if self.save_blocked {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "calendar file could not be backed up or is from a newer version; refusing to overwrite it",
            ));
        }
        let text = serde_json::to_vec_pretty(&self.document)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err.to_string()))?;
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
                // Multi-day events land on every day they touch, clamped to
                // the index window: one absurd duration must not create
                // millions of clones outside it.
                let first = start.date().max(from);
                let last = (end - Duration::seconds(1)).date().max(first).min(to);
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
        out.sort_by(|a, b| {
            a.start
                .cmp(&b.start)
                .then_with(|| a.title.cmp(&b.title))
                .then_with(|| a.event_id.cmp(&b.event_id))
        });
        // Multi-day occurrences appear once per day in the index; dedupe by
        // identity, not by adjacency (another event can sort between copies).
        let mut seen = std::collections::HashSet::new();
        out.retain(|occurrence| seen.insert((occurrence.event_id, occurrence.start)));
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
        let mut id = self.document.next_id.max(1);
        while self.document.events.iter().any(|e| e.id == id)
            || self.document.reminders.iter().any(|r| r.id == id)
        {
            id = id.saturating_add(1);
            if id == u64::MAX {
                break;
            }
        }
        self.document.next_id = id.saturating_add(1);
        id
    }

    pub fn add_event(&mut self, event: Event) -> u64 {
        let id = self.add_event_no_reindex(event);
        self.refresh_index();
        id
    }

    fn add_event_no_reindex(&mut self, event: Event) -> u64 {
        let mut event = event;
        event.sanitize();
        if event.id == 0 || self.document.events.iter().any(|e| e.id == event.id) {
            event.id = self.next_id();
        } else {
            self.document.next_id = self.document.next_id.max(event.id.saturating_add(1));
        }
        let id = event.id;
        self.document.events.push(event);
        self.touch();
        id
    }

    /// Turn a parsed quick-add line into an event.
    pub fn add_from_quick_add(
        &mut self,
        quick: &QuickAdd,
        now: NaiveDateTime,
        default_reminder: u32,
    ) -> Option<u64> {
        let start = quick.start?;
        let duration = quick
            .duration_min
            .unwrap_or(if quick.all_day { 24 * 60 } else { 30 });
        let lead = quick.lead_min.unwrap_or(default_reminder);
        let event = Event {
            id: 0,
            uid: String::new(),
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
            exdates: Vec::new(),
            alarms: if lead > 0 {
                vec![crate::model::Alarm::new(lead)]
            } else {
                Vec::new()
            },
            done: false,
            created: now,
        };
        Some(self.add_event(event))
    }

    pub fn update_event(&mut self, event: Event) {
        let mut event = event;
        event.sanitize();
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
        if let Some(event) = self.document.events.iter_mut().find(|event| event.id == id) {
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
            lead_min: lead_min.min(crate::model::MAX_LEAD_MIN),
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

    /// Import iCalendar `VEVENT`s: folded lines, escaped text, `DTEND` /
    /// `DURATION`, UTC (`Z`) and `TZID=` times converted to local, `EXDATE`,
    /// `RRULE`, and UID dedupe so re-importing the same file is a no-op.
    /// The whole batch is indexed once at the end.
    pub fn import_ics(&mut self, text: &str) -> usize {
        let unfolded = unfold_ics(text);
        let mut imported = 0;
        for block in unfolded.split("BEGIN:VEVENT").skip(1) {
            let block = block.split("END:VEVENT").next().unwrap_or("");
            // (name, params, value) per property line.
            let props: Vec<(String, String, String)> = block
                .lines()
                .filter_map(|line| {
                    let (left, value) = line.split_once(':')?;
                    let (name, params) = match left.split_once(';') {
                        Some((name, params)) => (name, params),
                        None => (left, ""),
                    };
                    Some((
                        name.trim().to_ascii_uppercase(),
                        params.to_string(),
                        value.trim().to_string(),
                    ))
                })
                .collect();
            let get = |key: &str| {
                props
                    .iter()
                    .find(|(name, _, _)| name == key)
                    .map(|(_, params, value)| (params.as_str(), value.as_str()))
            };
            let Some((_, summary)) = get("SUMMARY") else {
                continue;
            };
            let Some((start_params, start_text)) = get("DTSTART") else {
                continue;
            };
            let Some((start, all_day)) = parse_ics_datetime(start_params, start_text) else {
                continue;
            };
            let uid = get("UID").map(|(_, v)| unescape_ics(v)).unwrap_or_default();
            if !uid.is_empty() && self.document.events.iter().any(|event| event.uid == uid) {
                continue; // Already imported.
            }
            let duration_min = if let Some((end_params, end_text)) = get("DTEND") {
                parse_ics_datetime(end_params, end_text)
                    .map(|(end, _)| {
                        (end - start).num_minutes().clamp(0, i64::from(u32::MAX)) as u32
                    })
                    .unwrap_or(30)
            } else if let Some((_, duration)) = get("DURATION") {
                parse_ics_duration(duration).unwrap_or(30)
            } else if all_day {
                24 * 60
            } else {
                30
            };
            let mut exdates = Vec::new();
            for (name, params, value) in &props {
                if name == "EXDATE" {
                    for item in value.split(',') {
                        if let Some((when, _)) = parse_ics_datetime(params, item.trim()) {
                            exdates.push(when);
                        }
                    }
                }
            }
            let recurrence = get("RRULE").and_then(|(_, rule)| parse_rrule(rule));
            let event = Event {
                id: 0,
                uid,
                title: unescape_ics(summary),
                notes: get("DESCRIPTION")
                    .map(|(_, v)| unescape_ics(v))
                    .unwrap_or_default(),
                location: get("LOCATION")
                    .map(|(_, v)| unescape_ics(v))
                    .unwrap_or_default(),
                start,
                duration_min,
                all_day,
                calendar: "Imported".into(),
                color: "#7c9cff".into(),
                priority: 0,
                recurrence,
                exdates,
                alarms: vec![crate::model::Alarm::new(10)],
                done: false,
                created: Local::now().naive_local(),
            };
            self.add_event_no_reindex(event);
            imported += 1;
        }
        if imported > 0 {
            self.refresh_index();
        }
        imported
    }

    /// Export every event as an iCalendar document (the inverse of
    /// `import_ics`): floating local times, `DTEND`, `RRULE`, `EXDATE`,
    /// escaped text and stable UIDs.
    pub fn export_ics(&self) -> String {
        let mut out = String::from(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//CP-Desktop//Calendar//IT\r\n",
        );
        for event in &self.document.events {
            out.push_str("BEGIN:VEVENT\r\n");
            let uid = if event.uid.is_empty() {
                format!("cpdesktop-{}@local", event.id)
            } else {
                event.uid.clone()
            };
            out.push_str(&format!("UID:{}\r\n", escape_ics(&uid)));
            if event.all_day {
                out.push_str(&format!(
                    "DTSTART;VALUE=DATE:{}\r\n",
                    event.start.format("%Y%m%d")
                ));
                out.push_str(&format!(
                    "DTEND;VALUE=DATE:{}\r\n",
                    event.end().format("%Y%m%d")
                ));
            } else {
                out.push_str(&format!(
                    "DTSTART:{}\r\n",
                    event.start.format("%Y%m%dT%H%M%S")
                ));
                out.push_str(&format!(
                    "DTEND:{}\r\n",
                    event.end().format("%Y%m%dT%H%M%S")
                ));
            }
            out.push_str(&format!("SUMMARY:{}\r\n", escape_ics(&event.title)));
            if !event.location.is_empty() {
                out.push_str(&format!("LOCATION:{}\r\n", escape_ics(&event.location)));
            }
            if !event.notes.is_empty() {
                out.push_str(&format!("DESCRIPTION:{}\r\n", escape_ics(&event.notes)));
            }
            if let Some(rule) = &event.recurrence {
                out.push_str(&format!("RRULE:{}\r\n", rule.to_rrule()));
            }
            for exdate in &event.exdates {
                out.push_str(&format!("EXDATE:{}\r\n", exdate.format("%Y%m%dT%H%M%S")));
            }
            out.push_str("END:VEVENT\r\n");
        }
        out.push_str("END:VCALENDAR\r\n");
        out
    }
}

/// Undo iCalendar line folding (continuation lines start with space/tab).
fn unfold_ics(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            out.push_str(&line[1..]);
        } else {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line.trim_end_matches('\r'));
        }
    }
    out
}

fn unescape_ics(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape_ics(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

/// Parse an iCalendar date/time value with its parameters. Returns the local
/// naive time and whether it was a plain date (all-day). Handles floating
/// local, UTC `Z`, and `TZID=Area/City` (converted via chrono-tz).
fn parse_ics_datetime(params: &str, value: &str) -> Option<(NaiveDateTime, bool)> {
    let value = value.trim();
    // Plain date: 20260401
    if value.len() == 8 && value.chars().all(|c| c.is_ascii_digit()) {
        let date = NaiveDate::parse_from_str(value, "%Y%m%d").ok()?;
        return date.and_hms_opt(0, 0, 0).map(|dt| (dt, true));
    }
    let tzid = params
        .split(';')
        .find_map(|param| param.trim().strip_prefix("TZID="))
        .map(|tz| tz.trim_matches('"').to_string());
    if let Some(utc) = value.strip_suffix('Z') {
        let naive = NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S").ok()?;
        let local = chrono::Utc
            .from_utc_datetime(&naive)
            .with_timezone(&Local)
            .naive_local();
        return Some((local, false));
    }
    let naive = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")
        .ok()
        .or_else(|| value.parse::<NaiveDateTime>().ok())?;
    if let Some(tzid) = tzid {
        if let Ok(tz) = tzid.parse::<chrono_tz::Tz>() {
            if let Some(local) = tz
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Local).naive_local())
            {
                return Some((local, false));
            }
        }
    }
    Some((naive, false))
}

/// `PT1H30M`, `P1D`, `P1DT2H`, `PT45M` → minutes (checked arithmetic).
fn parse_ics_duration(value: &str) -> Option<u32> {
    let value = value.trim().strip_prefix('P')?;
    let (days_part, time_part) = match value.split_once('T') {
        Some((days, time)) => (days, time),
        None => (value, ""),
    };
    let mut total: u32 = 0;
    if let Some(days) = days_part.strip_suffix('D') {
        total = total.checked_add(days.parse::<u32>().ok()?.checked_mul(24 * 60)?)?;
    } else if !days_part.is_empty() {
        return None;
    }
    let mut number = String::new();
    for c in time_part.chars() {
        if c.is_ascii_digit() {
            number.push(c);
        } else {
            let amount: u32 = number.parse().ok()?;
            number.clear();
            let factor = match c {
                'H' => 60,
                'M' => 1,
                'S' => 0,
                _ => return None,
            };
            total = total.checked_add(amount.checked_mul(factor)?)?;
        }
    }
    Some(total)
}

fn validate_document(document: &mut Document) {
    let mut seen = std::collections::HashSet::new();
    let mut max_id: u64 = 0;
    for event in &mut document.events {
        event.sanitize();
        if event.id == 0 || !seen.insert(event.id) {
            // Duplicate/zero ids: give the later copy a fresh id.
            let mut fresh = max_id.saturating_add(1).max(1);
            while seen.contains(&fresh) {
                fresh = fresh.saturating_add(1);
            }
            event.id = fresh;
            seen.insert(fresh);
        }
        max_id = max_id.max(event.id);
    }
    for reminder in &mut document.reminders {
        reminder.lead_min = reminder.lead_min.min(crate::model::MAX_LEAD_MIN);
        reminder.priority = reminder.priority.min(2);
        if reminder.id == 0 || !seen.insert(reminder.id) {
            let mut fresh = max_id.saturating_add(1).max(1);
            while seen.contains(&fresh) {
                fresh = fresh.saturating_add(1);
            }
            reminder.id = fresh;
            seen.insert(fresh);
        }
        max_id = max_id.max(reminder.id);
    }
    document.next_id = document.next_id.max(max_id.saturating_add(1)).max(1);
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
                    let day = day.trim().to_ascii_uppercase();
                    let code = if day.len() > 2 {
                        &day[day.len() - 2..]
                    } else {
                        &day
                    };
                    by_day.push(match code {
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
                // First 8 chars, never slicing inside a multibyte char.
                let head: String = value.chars().take(8).collect();
                until = chrono::NaiveDate::parse_from_str(&head, "%Y%m%d").ok()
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
            uid: String::new(),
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
            exdates: Vec::new(),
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

    #[test]
    fn corrupt_file_is_backed_up_not_overwritten() {
        let path =
            std::env::temp_dir().join(format!("vetro-test-corrupt-{}.json", std::process::id()));
        std::fs::write(&path, b"{not json").unwrap();
        let mut store = CalendarStore::open(&path);
        assert!(store.events().is_empty());
        // Original moved aside, fresh save works and does not clobber it.
        store.save().expect("save after backup");
        let backups: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|entry| {
                entry.file_name().to_string_lossy().starts_with(&format!(
                    "{}.broken-",
                    path.file_name().unwrap().to_string_lossy()
                ))
            })
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read(backups[0].path()).unwrap(), b"{not json");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(backups[0].path());
    }

    #[test]
    fn ics_import_real_world_and_export_roundtrip() {
        let mut store = temp_store("ics-real");
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:abc-1\r\nSUMMARY:Riunione\\, lunga\r\n  continuazione\r\nDTSTART;TZID=Europe/Rome:20260401T090000\r\nDTEND;TZID=Europe/Rome:20260401T103000\r\nLOCATION:Sala\\; 2\r\nRRULE:FREQ=WEEKLY;BYDAY=WE\r\nEXDATE;TZID=Europe/Rome:20260408T090000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:abc-2\r\nSUMMARY:Utc event\r\nDTSTART:20260402T070000Z\r\nDURATION:PT45M\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        assert_eq!(store.import_ics(ics), 2);
        // Re-import is a no-op thanks to UID dedupe.
        assert_eq!(store.import_ics(ics), 0);
        let first = &store.events()[0];
        assert_eq!(first.title, "Riunione, lunga continuazione");
        assert_eq!(first.location, "Sala; 2");
        assert_eq!(first.duration_min, 90);
        assert_eq!(first.exdates.len(), 1);
        assert_eq!(store.events()[1].duration_min, 45);
        let exported = store.export_ics();
        assert!(exported.contains("UID:abc-1"));
        assert!(exported.contains("SUMMARY:Riunione\\, lunga continuazione"));
        assert!(exported.contains("EXDATE:"));
        // Roundtrip into a fresh store keeps both events.
        let mut other = temp_store("ics-roundtrip");
        assert_eq!(other.import_ics(&exported), 2);
    }

    #[test]
    fn range_dedupes_multiday_with_interleaved_event() {
        let mut store = temp_store("range-dedup");
        let day = store.today();
        let mut long = event(day.and_hms_opt(9, 0, 0).unwrap(), "Long");
        long.duration_min = 3 * 24 * 60;
        store.add_event(long);
        store.add_event(event(day.and_hms_opt(9, 0, 0).unwrap(), "Aardvark"));
        let range = store.range(day, day + Duration::days(2));
        assert_eq!(range.iter().filter(|o| o.title == "Long").count(), 1);
        assert_eq!(range.len(), 2);
    }

    #[test]
    fn huge_duration_index_is_clamped() {
        let mut store = temp_store("huge-duration");
        let day = store.today();
        let mut huge = event(day.and_hms_opt(9, 0, 0).unwrap(), "Huge");
        huge.duration_min = u32::MAX;
        store.add_event(huge);
        // Sanitized to a year; index window is ~407 days, so bounded.
        assert_eq!(
            store.events()[0].duration_min,
            crate::model::MAX_DURATION_MIN
        );
        let (from, to) = store.indexed_range();
        assert!(store.density(from, to).len() <= 408);
    }
}
