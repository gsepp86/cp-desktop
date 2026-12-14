//! Natural-language quick add, Italian and English.
//!
//! `domani 15:30 dentista per 45m` becomes an event titled "Dentista" tomorrow at
//! 15:30 lasting 45 minutes. `every monday 9:00 standup !!` becomes a weekly
//! series with high priority. Everything unmatched stays in the title, so a
//! plain sentence still works — nothing is ever lost to a failed parse.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};

use crate::recur::{Frequency, Recurrence};

#[derive(Debug, Clone, Default)]
pub struct QuickAdd {
    pub title: String,
    pub start: Option<NaiveDateTime>,
    pub duration_min: Option<u32>,
    pub recurrence: Option<Recurrence>,
    pub lead_min: Option<u32>,
    pub priority: u8,
    pub all_day: bool,
    /// Tokens that were understood, shown as chips for confirmation.
    pub matched: Vec<String>,
}

impl QuickAdd {
    pub fn is_empty(&self) -> bool {
        self.title.trim().is_empty() && self.start.is_none()
    }

    /// One-line preview under the input box.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        match self.start {
            Some(start) => {
                if self.all_day {
                    parts.push(start.format("%a %-d %b").to_string());
                } else {
                    parts.push(start.format("%a %-d %b, %H:%M").to_string());
                }
            }
            None => parts.push("no date".into()),
        }
        if let Some(minutes) = self.duration_min {
            if minutes >= 60 {
                parts.push(format!("{}h{:02}", minutes / 60, minutes % 60));
            } else {
                parts.push(format!("{minutes}m"));
            }
        }
        if let Some(rule) = &self.recurrence {
            parts.push(rule.describe());
        }
        if let Some(lead) = self.lead_min {
            if lead > 0 {
                parts.push(format!("alarm {lead}m before"));
            }
        }
        if self.priority > 0 {
            parts.push(format!("priority {}", self.priority));
        }
        parts.join(" · ")
    }
}

const ITALIAN_WEEKDAYS: &[(&str, Weekday)] = &[
    ("lunedi", Weekday::Mon),
    ("lunedì", Weekday::Mon),
    ("martedi", Weekday::Tue),
    ("martedì", Weekday::Tue),
    ("mercoledi", Weekday::Wed),
    ("mercoledì", Weekday::Wed),
    ("giovedi", Weekday::Thu),
    ("giovedì", Weekday::Thu),
    ("venerdi", Weekday::Fri),
    ("venerdì", Weekday::Fri),
    ("sabato", Weekday::Sat),
    ("domenica", Weekday::Sun),
];

const ENGLISH_WEEKDAYS: &[(&str, Weekday)] = &[
    ("monday", Weekday::Mon),
    ("tuesday", Weekday::Tue),
    ("wednesday", Weekday::Wed),
    ("thursday", Weekday::Thu),
    ("friday", Weekday::Fri),
    ("saturday", Weekday::Sat),
    ("sunday", Weekday::Sun),
];

const MONTHS: &[(&str, u32)] = &[
    ("gennaio", 1),
    ("gen", 1),
    ("febbraio", 2),
    ("feb", 2),
    ("marzo", 3),
    ("mar", 3),
    ("aprile", 4),
    ("apr", 4),
    ("maggio", 5),
    ("mag", 5),
    ("giugno", 6),
    ("giu", 6),
    ("luglio", 7),
    ("lug", 7),
    ("agosto", 8),
    ("ago", 8),
    ("settembre", 9),
    ("set", 9),
    ("ottobre", 10),
    ("ott", 10),
    ("novembre", 11),
    ("nov", 11),
    ("dicembre", 12),
    ("dic", 12),
];

fn weekday_of(word: &str) -> Option<Weekday> {
    let clean = word.trim_end_matches(',');
    // Exact names or 3-letter abbreviations only: prefix matching turned
    // "marte" (Mars) into Tuesday and "giove" (Jupiter) into Thursday.
    const ABBREV: &[(&str, Weekday)] = &[
        ("lun", Weekday::Mon),
        ("mar", Weekday::Tue),
        ("mer", Weekday::Wed),
        ("gio", Weekday::Thu),
        ("ven", Weekday::Fri),
        ("sab", Weekday::Sat),
        ("dom", Weekday::Sun),
        ("mon", Weekday::Mon),
        ("tue", Weekday::Tue),
        ("wed", Weekday::Wed),
        ("thu", Weekday::Thu),
        ("fri", Weekday::Fri),
        ("sat", Weekday::Sat),
        ("sun", Weekday::Sun),
    ];
    ITALIAN_WEEKDAYS
        .iter()
        .chain(ENGLISH_WEEKDAYS.iter())
        .chain(ABBREV.iter())
        .find(|(name, _)| *name == clean)
        .map(|(_, day)| *day)
}

fn month_of(word: &str) -> Option<u32> {
    let clean = word.trim_end_matches(['.', ',']);
    MONTHS
        .iter()
        .find(|(name, _)| *name == clean)
        .map(|(_, month)| *month)
}

/// Minutes in one of the unit words that can follow a bare number.
fn unit_minutes(word: &str) -> Option<u32> {
    match word {
        "m" | "min" | "mins" | "minuto" | "minuti" | "minute" | "minutes" => Some(1),
        "h" | "hr" | "hrs" | "ora" | "ore" | "hour" | "hours" => Some(60),
        "day" | "days" | "giorno" | "giorni" => Some(60 * 24),
        _ => None,
    }
}

fn is_filler(word: &str) -> bool {
    // Only the words the parser itself consumes are dropped: the rest of the
    // sentence is the title, so "comprare il pane" keeps its article.
    matches!(
        word,
        "alle"
            | "ore"
            | "al"
            | "at"
            | "per"
            | "for"
            | "of"
            | "da"
            | "tra"
            | "fra"
            | "next"
            | "prossimo"
            | "prossima"
            | "ogni"
            | "every"
            | "each"
            | "circa"
            | "about"
    )
}

/// Parse `hh:mm`, `hh.mm`, `9am`. A bare number is a time only when
/// `allow_bare` (after `alle`/`at`/`ore`): "comprare 3 mele" is not 03:00.
fn parse_time(word: &str) -> Option<NaiveTime> {
    parse_time_inner(word, false)
}

fn parse_time_inner(word: &str, allow_bare: bool) -> Option<NaiveTime> {
    let lower = word.to_lowercase();
    let mut suffix_pm = false;
    let mut core = lower.as_str();
    if let Some(stripped) = core.strip_suffix("pm") {
        suffix_pm = true;
        core = stripped;
    } else if let Some(stripped) = core.strip_suffix("am") {
        core = stripped;
    } else if let Some(stripped) = core.strip_suffix('h') {
        core = stripped;
    }
    let (hours, minutes) = if let Some((h, m)) = core.split_once([':', '.']) {
        (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?)
    } else {
        if !allow_bare && !suffix_pm && !lower.ends_with("am") {
            return None;
        }
        let value = core.parse::<u32>().ok()?;
        if value > 23 {
            return None;
        }
        (value, 0)
    };
    let mut hours = hours;
    if suffix_pm && hours < 12 {
        hours += 12;
    }
    if hours >= 24 || minutes >= 60 {
        return None;
    }
    NaiveTime::from_hms_opt(hours, minutes, 0)
}

/// `30m`, `45min`, `1h`, `1h30`, `2 ore`. Checked arithmetic with a sane
/// cap: `100000000h30` must not overflow-panic or wrap to a tiny duration.
fn parse_duration(word: &str) -> Option<(u32, bool)> {
    const MAX: u32 = crate::model::MAX_DURATION_MIN;
    let lower = word.to_lowercase();
    if let Some((hours, minutes)) = lower.split_once('h') {
        if !hours.is_empty() && !minutes.is_empty() {
            if let (Ok(hours), Ok(minutes)) = (hours.parse::<u32>(), minutes.parse::<u32>()) {
                let total = hours.checked_mul(60)?.checked_add(minutes)?;
                return (total <= MAX).then_some((total, true));
            }
        }
    }
    let unit = |u: &str| -> Option<(u32, bool)> {
        let rest = lower.strip_suffix(u)?;
        if rest.is_empty() {
            return None;
        }
        let value = rest.parse::<u32>().ok()?;
        let minutes = match u {
            "h" | "ora" | "ore" => value.checked_mul(60)?,
            "g" | "gg" => value.checked_mul(60 * 24)?,
            _ => value,
        };
        (minutes <= MAX).then_some((minutes, true))
    };
    for suffix in [
        "minuti", "minuto", "mins", "min", "ore", "ora", "hours", "hour", "hrs", "hr", "h", "m",
    ] {
        if let Some(found) = unit(suffix) {
            return Some(found);
        }
    }
    None
}

/// The coming `day`, today included: "giovedì 15:00" said on Thursday
/// morning means today (assembly pushes it a week if the time has passed).
fn next_weekday(now: NaiveDate, day: Weekday) -> NaiveDate {
    let today = now.weekday().num_days_from_monday() as i64;
    let target = day.num_days_from_monday() as i64;
    let delta = (target - today).rem_euclid(7);
    now + Duration::days(delta)
}

/// Strictly next week when today is that weekday ("prossimo lunedì").
fn next_weekday_strict(now: NaiveDate, day: Weekday) -> NaiveDate {
    let date = next_weekday(now, day);
    if date == now {
        now + Duration::days(7)
    } else {
        date
    }
}

/// `12/03`, `12-03-2026`, `2026-03-12`.
fn parse_numeric_date(word: &str, now: NaiveDate) -> Option<NaiveDate> {
    let parts: Vec<&str> = word.split(['/', '-', '.']).collect();
    match parts.len() {
        2 => {
            let day = parts[0].parse::<u32>().ok()?;
            let month = parts[1].parse::<u32>().ok()?;
            let year = if month < now.month() || (month == now.month() && day < now.day()) {
                now.year() + 1
            } else {
                now.year()
            };
            NaiveDate::from_ymd_opt(year, month, day)
        }
        3 => {
            if parts[0].len() == 4 {
                let year = parts[0].parse::<i32>().ok()?;
                let month = parts[1].parse::<u32>().ok()?;
                let day = parts[2].parse::<u32>().ok()?;
                NaiveDate::from_ymd_opt(year, month, day)
            } else {
                let day = parts[0].parse::<u32>().ok()?;
                let month = parts[1].parse::<u32>().ok()?;
                let year = parts[2].parse::<i32>().ok()?;
                NaiveDate::from_ymd_opt(if year < 100 { 2000 + year } else { year }, month, day)
            }
        }
        _ => None,
    }
}

pub fn parse_quick_add(input: &str, now: NaiveDateTime) -> QuickAdd {
    let mut out = QuickAdd::default();
    let today = now.date();
    let mut date: Option<NaiveDate> = None;
    let mut weekday_date = false;
    let mut time: Option<NaiveTime> = None;
    let mut all_day = false;
    let mut title_words: Vec<String> = Vec::new();

    let words: Vec<String> = input
        .split_whitespace()
        .map(|word| word.to_string())
        .collect();

    let mut index = 0;
    while index < words.len() {
        let raw = words[index].clone();
        let word = raw.to_lowercase();
        let next = words.get(index + 1).map(|w| w.to_lowercase());
        let next2 = words.get(index + 2).map(|w| w.to_lowercase());

        // Priority markers: `!`, `!!`, `urgent`, `urgente`.
        if !raw.is_empty() && raw.chars().all(|c| c == '!') {
            out.priority = out.priority.max(raw.len().min(2) as u8);
            out.matched.push(raw.clone());
            index += 1;
            continue;
        }
        if matches!(
            word.as_str(),
            "urgente" | "urgent" | "important" | "importante"
        ) {
            out.priority = out.priority.max(2);
            out.matched.push(raw.clone());
            index += 1;
            continue;
        }

        // Recurrence: "ogni giorno", "every monday", "ogni 2 settimane".
        if matches!(word.as_str(), "ogni" | "every" | "each") {
            let mut consumed = 1;
            let mut interval = 1;
            let mut cursor = index + 1;
            if let Some(token) = words.get(cursor) {
                if let Ok(value) = token.parse::<u32>() {
                    interval = value.clamp(1, 1000);
                    cursor += 1;
                    consumed += 1;
                }
            }
            if let Some(unit) = words.get(cursor).map(|w| w.to_lowercase()) {
                let freq = match unit.as_str() {
                    "giorno" | "giorni" | "day" | "days" => Some(Frequency::Daily),
                    "settimana" | "settimane" | "week" | "weeks" => Some(Frequency::Weekly),
                    "mese" | "mesi" | "month" | "months" => Some(Frequency::Monthly),
                    "anno" | "anni" | "year" | "years" => Some(Frequency::Yearly),
                    _ => weekday_of(&unit).map(|_| Frequency::Weekly),
                };
                if let Some(freq) = freq {
                    consumed += 1;
                    let mut rule = match freq {
                        Frequency::Daily => Recurrence::daily(),
                        Frequency::Weekly => Recurrence::weekly(),
                        Frequency::Monthly => Recurrence::monthly(),
                        Frequency::Yearly => Recurrence::yearly(),
                    }
                    .every(interval);
                    if freq == Frequency::Weekly {
                        if let Some(day) = weekday_of(&unit) {
                            if date.is_none() {
                                date = Some(next_weekday(today, day));
                            }
                            rule = rule.on_days(vec![day]);
                        } else if let Some(day) = words.get(cursor + 1).and_then(|w| weekday_of(w))
                        {
                            // "ogni settimana lunedì": weekday after the unit.
                            consumed += 1;
                            if date.is_none() {
                                date = Some(next_weekday(today, day));
                            }
                            rule = rule.on_days(vec![day]);
                        }
                    }
                    out.recurrence = Some(rule);
                    out.matched.push(words[index..index + consumed].join(" "));
                    index += consumed;
                    continue;
                }
            }
        }

        // "tra 3 giorni" / "in 3 days" / "tra 30 minuti"
        if matches!(word.as_str(), "tra" | "in" | "fra") {
            if let (Some(number), Some(unit)) = (
                next.as_ref().and_then(|n| n.parse::<i64>().ok()),
                next2.as_deref(),
            ) {
                // Checked and capped: a huge count must not overflow or
                // land in the year 100000.
                let relative = |duration: Duration| -> Option<(NaiveDate, Option<NaiveTime>)> {
                    let target = now.checked_add_signed(duration)?;
                    Some((
                        target.date(),
                        Some(target.time().with_second(0).unwrap_or(target.time())),
                    ))
                };
                let outcome: Option<(NaiveDate, Option<NaiveTime>)> = match unit {
                    "giorni" | "giorno" | "days" | "day" if (0..=3660).contains(&number) => today
                        .checked_add_signed(Duration::days(number))
                        .map(|date| (date, None)),
                    "settimane" | "settimana" | "weeks" | "week" if (0..=520).contains(&number) => {
                        today
                            .checked_add_signed(Duration::days(number * 7))
                            .map(|date| (date, None))
                    }
                    "mesi" | "mese" | "months" | "month" if (0..=120).contains(&number) => today
                        .checked_add_signed(Duration::days(number * 30))
                        .map(|date| (date, None)),
                    "ore" | "ora" | "hours" | "hour" if (0..=24 * 366).contains(&number) => {
                        relative(Duration::hours(number))
                    }
                    "minuti" | "minuto" | "minutes" | "minute" | "min"
                        if (0..=60 * 24 * 366).contains(&number) =>
                    {
                        relative(Duration::minutes(number))
                    }
                    _ => None,
                };
                if let Some((target_date, target_time)) = outcome {
                    date = Some(target_date);
                    if time.is_none() {
                        time = target_time;
                    }
                    out.matched.push(words[index..index + 3].join(" "));
                    index += 3;
                    continue;
                }
            }
        }

        // "30 minuti prima" / "10 min before": number, unit, then "prima".
        if matches!(
            next2.as_deref(),
            Some("prima") | Some("before") | Some("earlier")
        ) {
            if let (Ok(value), Some(factor)) =
                (word.parse::<u32>(), next.as_deref().and_then(unit_minutes))
            {
                out.lead_min = value
                    .checked_mul(factor)
                    .map(|lead| lead.min(crate::model::MAX_LEAD_MIN));
                out.matched.push(words[index..index + 3].join(" "));
                index += 3;
                continue;
            }
        }

        // "30 minuti prima" / "10m before"
        if matches!(
            next.as_deref(),
            Some("prima") | Some("before") | Some("earlier")
        ) {
            if let Some((minutes, _)) = parse_duration(&word) {
                out.lead_min = Some(minutes);
                out.matched.push(words[index..index + 2].join(" "));
                index += 2;
                continue;
            }
        }

        // Durations: "per 45m", "for 1h30", "per 2 ore", "45 min".
        if matches!(word.as_str(), "per" | "for" | "di") && next.is_some() {
            if let Some((minutes, _)) = parse_duration(&words[index + 1]) {
                out.duration_min = Some(minutes);
                out.matched.push(words[index..index + 2].join(" "));
                index += 2;
                continue;
            }
            if let (Ok(value), Some(factor)) = (
                words[index + 1].parse::<u32>(),
                next2.as_deref().and_then(unit_minutes),
            ) {
                if let Some(minutes) = value
                    .checked_mul(factor)
                    .filter(|m| *m <= crate::model::MAX_DURATION_MIN)
                {
                    out.duration_min = Some(minutes);
                    out.matched.push(words[index..index + 3].join(" "));
                    index += 3;
                    continue;
                }
            }
        }
        // Bare "2 ore" / "45 minuti" as a duration.
        if let (Ok(value), Some(factor)) =
            (word.parse::<u32>(), next.as_deref().and_then(unit_minutes))
        {
            if let Some(minutes) = value
                .checked_mul(factor)
                .filter(|m| *m <= crate::model::MAX_DURATION_MIN)
            {
                out.duration_min = Some(minutes);
                out.matched.push(words[index..index + 2].join(" "));
                index += 2;
                continue;
            }
        }
        if let Some((minutes, explicit)) = parse_duration(&raw) {
            // A bare number is a duration only with a unit suffix.
            if explicit && (raw.len() > 1 || word.ends_with('h') || word.ends_with('m')) {
                out.duration_min = Some(minutes);
                out.matched.push(raw.clone());
                index += 1;
                continue;
            }
        }

        // Dates.
        if let Some(parsed) = parse_numeric_date(&word, today) {
            date = Some(parsed);
            out.matched.push(raw.clone());
            index += 1;
            continue;
        }
        match word.as_str() {
            "oggi" | "today" => {
                date = Some(today);
                out.matched.push(raw.clone());
                index += 1;
                continue;
            }
            "domani" | "tomorrow" => {
                date = Some(today + Duration::days(1));
                out.matched.push(raw.clone());
                index += 1;
                continue;
            }
            "dopodomani" => {
                date = Some(today + Duration::days(2));
                out.matched.push(raw.clone());
                index += 1;
                continue;
            }
            "ieri" | "yesterday" => {
                date = Some(today - Duration::days(1));
                out.matched.push(raw.clone());
                index += 1;
                continue;
            }
            "tutto" | "all-day" | "all"
                if matches!(next.as_deref(), Some("il") | Some("day") | Some("giorno")) =>
            {
                all_day = true;
                out.matched.push(words[index..index + 2].join(" "));
                index += 2;
                continue;
            }
            _ => {}
        }

        // "prossimo lunedì" / "next monday"
        if matches!(word.as_str(), "prossimo" | "prossima" | "next") {
            if let Some(day) = next.as_deref().and_then(weekday_of) {
                date = Some(next_weekday_strict(today, day));
                out.matched.push(words[index..index + 2].join(" "));
                index += 2;
                continue;
            }
        }
        if let Some(day) = weekday_of(&word) {
            date = Some(next_weekday(today, day));
            weekday_date = true;
            out.matched.push(raw.clone());
            index += 1;
            continue;
        }

        // "12 marzo" / "12 mar 2026"
        if let Ok(day) = word.parse::<u32>() {
            if let Some(month) = next.as_deref().and_then(month_of) {
                let explicit_year = words
                    .get(index + 2)
                    .and_then(|y| y.parse::<i32>().ok())
                    .filter(|y| (1900..=2200).contains(y));
                let year = explicit_year.unwrap_or(today.year());
                if let Some(mut parsed) = NaiveDate::from_ymd_opt(year, month, day) {
                    if explicit_year.is_none() && parsed < today {
                        // "12 marzo" said in December means next March.
                        if let Some(rolled) = NaiveDate::from_ymd_opt(year + 1, month, day) {
                            parsed = rolled;
                        }
                    }
                    date = Some(parsed);
                    let consumed = if explicit_year.is_some() { 3 } else { 2 };
                    out.matched.push(words[index..index + consumed].join(" "));
                    index += consumed;
                    continue;
                }
            }
        }

        // Times: "15:30", "9am", "alle 15".
        if let Some(parsed) = parse_time(&word) {
            time = Some(parsed);
            out.matched.push(raw.clone());
            index += 1;
            continue;
        }
        if matches!(word.as_str(), "alle" | "at" | "ore") {
            if let Some(parsed) = next.as_ref().and_then(|n| parse_time_inner(n, true)) {
                time = Some(parsed);
                out.matched.push(words[index..index + 2].join(" "));
                index += 2;
                continue;
            }
        }
        if matches!(word.as_str(), "mezzogiorno" | "noon") {
            time = Some(NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default());
            out.matched.push(raw.clone());
            index += 1;
            continue;
        }
        if matches!(word.as_str(), "mezzanotte" | "midnight") {
            time = Some(NaiveTime::from_hms_opt(0, 0, 0).unwrap_or_default());
            out.matched.push(raw.clone());
            index += 1;
            continue;
        }

        if !is_filler(&word) {
            title_words.push(raw);
        }
        index += 1;
    }

    // Assemble the start instant.
    if all_day {
        let day = date.unwrap_or(today);
        out.start = day.and_hms_opt(0, 0, 0);
        out.all_day = true;
    } else if let Some(time) = time {
        let date = match date {
            // "giovedì 9:00" said Thursday at 10:00 means next Thursday;
            // at 08:00 it means today.
            Some(day) if weekday_date && day == today && today.and_time(time) <= now => {
                Some(today + Duration::days(7))
            }
            other => other,
        };
        let day = date.unwrap_or_else(|| {
            // No date given: pick today, or tomorrow if the time already passed.
            let candidate = today.and_time(time);
            if candidate <= now {
                today + Duration::days(1)
            } else {
                today
            }
        });
        out.start = Some(day.and_time(time));
    } else if let Some(date) = date {
        // A date without a time is an all-day event.
        out.start = date.and_hms_opt(9, 0, 0);
        out.all_day = true;
    }

    // A recurring rule without a concrete day keeps the anchor on the start day.
    if let Some(rule) = &mut out.recurrence {
        if rule.freq == Frequency::Weekly && rule.by_day.is_empty() {
            if let Some(start) = out.start {
                rule.by_day = vec![crate::recur::weekday_index(start.weekday())];
            }
        }
    }

    out.title = title_words.join(" ");
    if let Some(first) = out.title.chars().next() {
        if first.is_lowercase() {
            let mut chars = out.title.chars();
            if let Some(head) = chars.next() {
                out.title = format!("{}{}", head.to_uppercase(), chars.as_str());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, min, 0)
            .unwrap()
    }

    #[test]
    fn italian_quick_add() {
        let now = at(2026, 3, 5, 10, 0); // a Thursday
        let parsed = parse_quick_add("domani 15:30 dentista per 45m", now);
        assert_eq!(parsed.title, "Dentista");
        assert_eq!(parsed.start, Some(at(2026, 3, 6, 15, 30)));
        assert_eq!(parsed.duration_min, Some(45));
        assert!(!parsed.all_day);
    }

    #[test]
    fn english_recurring_with_priority() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("every monday 9:00 standup !!", now);
        assert_eq!(parsed.title, "Standup");
        assert_eq!(parsed.priority, 2);
        let rule = parsed.recurrence.expect("weekly rule");
        assert_eq!(rule.freq, Frequency::Weekly);
        assert_eq!(rule.by_day, vec![0]);
        assert_eq!(parsed.start, Some(at(2026, 3, 9, 9, 0)));
    }

    #[test]
    fn date_without_time_becomes_all_day() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("12 marzo compleanno", now);
        assert!(parsed.all_day);
        assert_eq!(parsed.start, Some(at(2026, 3, 12, 9, 0)));
        assert_eq!(parsed.title, "Compleanno");
    }

    #[test]
    fn relative_hours() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("in 3 ore call", now);
        assert_eq!(parsed.start, Some(at(2026, 3, 5, 13, 0)));
    }

    #[test]
    fn reminder_lead_time() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("domani 09:00 volo 30 minuti prima", now);
        assert_eq!(parsed.lead_min, Some(30));
        assert_eq!(parsed.title, "Volo");
    }

    #[test]
    fn unparsed_text_is_kept() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("comprare il pane", now);
        assert_eq!(parsed.title, "Comprare il pane");
        assert!(parsed.start.is_none());
    }

    #[test]
    fn time_only_picks_tomorrow_when_passed() {
        let now = at(2026, 3, 5, 18, 0);
        let parsed = parse_quick_add("alle 9 palestra", now);
        assert_eq!(parsed.start, Some(at(2026, 3, 6, 9, 0)));
    }

    #[test]
    fn every_other_week() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("ogni 2 settimane review", now);
        let rule = parsed.recurrence.expect("weekly");
        assert_eq!(rule.freq, Frequency::Weekly);
        assert_eq!(rule.interval, 2);
    }

    #[test]
    fn overflow_inputs_do_not_panic_or_wrap() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("domani dentista 100000000h30", now);
        assert_eq!(parsed.duration_min, None);
        let parsed = parse_quick_add("tra 999999999 settimane call", now);
        assert!(parsed.start.is_none() || parsed.title.contains("999999999"));
        let parsed = parse_quick_add("domani volo 99999999 ore prima", now);
        assert!(parsed
            .lead_min
            .map(|l| l <= crate::model::MAX_LEAD_MIN)
            .unwrap_or(true));
    }

    #[test]
    fn bare_numbers_and_named_months() {
        let now = at(2026, 12, 5, 10, 0);
        let parsed = parse_quick_add("comprare 3 mele", now);
        assert!(parsed.start.is_none());
        assert_eq!(parsed.title, "Comprare 3 mele");
        let parsed = parse_quick_add("12 marzo 2026 compleanno", now);
        assert_eq!(parsed.start, Some(at(2026, 3, 12, 9, 0)));
        assert_eq!(parsed.title, "Compleanno");
        // No year, already past: rolls to next year.
        let parsed = parse_quick_add("12 marzo compleanno", now);
        assert_eq!(parsed.start, Some(at(2027, 3, 12, 9, 0)));
    }

    #[test]
    fn per_hours_and_tra_minutes() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("domani 15:00 riunione per 2 ore", now);
        assert_eq!(parsed.duration_min, Some(120));
        assert_eq!(parsed.start, Some(at(2026, 3, 6, 15, 0)));
        assert_eq!(parsed.title, "Riunione");
        let parsed = parse_quick_add("tra 30 minuti call", now);
        assert_eq!(parsed.start, Some(at(2026, 3, 5, 10, 30)));
    }

    #[test]
    fn weekday_today_with_later_time_stays_today() {
        // 2026-03-05 is a Thursday.
        let morning = at(2026, 3, 5, 8, 0);
        let parsed = parse_quick_add("giovedì 15:00 dentista", morning);
        assert_eq!(parsed.start, Some(at(2026, 3, 5, 15, 0)));
        let evening = at(2026, 3, 5, 18, 0);
        let parsed = parse_quick_add("giovedì 15:00 dentista", evening);
        assert_eq!(parsed.start, Some(at(2026, 3, 12, 15, 0)));
        // Mars/Jupiter are not weekdays.
        let parsed = parse_quick_add("marte e giove", morning);
        assert!(parsed.start.is_none());
    }

    #[test]
    fn every_week_on_weekday() {
        let now = at(2026, 3, 5, 10, 0);
        let parsed = parse_quick_add("ogni settimana lunedì 9:00 standup", now);
        let rule = parsed.recurrence.expect("weekly");
        assert_eq!(rule.by_day, vec![0]);
        assert_eq!(parsed.title, "Standup");
    }
}
