//! Recurrence rules, a deliberate subset of RFC 5545 RRULE:
//! `FREQ`, `INTERVAL`, `BYDAY`, `COUNT`, `UNTIL`.
//!
//! Expansion walks the days in the requested window and asks each day whether
//! it matches. That is O(days in window) with no allocation per event, which
//! for a month view is about 40 comparisons — far cheaper than a general RRULE
//! iterator and enough for a desktop calendar.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Weekday};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Frequency {
    pub fn short(self) -> &'static str {
        match self {
            Frequency::Daily => "day",
            Frequency::Weekly => "week",
            Frequency::Monthly => "month",
            Frequency::Yearly => "year",
        }
    }

    /// Parse `FREQ=WEEKLY`-style text.
    pub fn parse(text: &str) -> Option<Frequency> {
        match text.to_ascii_uppercase().as_str() {
            "DAILY" | "DAY" | "GIORNO" => Some(Frequency::Daily),
            "WEEKLY" | "WEEK" | "SETTIMANA" => Some(Frequency::Weekly),
            "MONTHLY" | "MONTH" | "MESE" => Some(Frequency::Monthly),
            "YEARLY" | "YEAR" | "ANNO" => Some(Frequency::Yearly),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Recurrence {
    pub freq: Frequency,
    #[serde(default = "one")]
    pub interval: u32,
    /// `BYDAY`, as `Weekday` numbers (0 = Monday).
    #[serde(default)]
    pub by_day: Vec<u8>,
    #[serde(default)]
    pub count: Option<u32>,
    #[serde(default)]
    pub until: Option<NaiveDate>,
}

fn one() -> u32 {
    1
}

impl Recurrence {
    pub fn daily() -> Recurrence {
        Recurrence {
            freq: Frequency::Daily,
            interval: 1,
            by_day: Vec::new(),
            count: None,
            until: None,
        }
    }

    pub fn weekly() -> Recurrence {
        Recurrence {
            freq: Frequency::Weekly,
            ..Recurrence::daily()
        }
    }

    pub fn monthly() -> Recurrence {
        Recurrence {
            freq: Frequency::Monthly,
            ..Recurrence::daily()
        }
    }

    pub fn yearly() -> Recurrence {
        Recurrence {
            freq: Frequency::Yearly,
            ..Recurrence::daily()
        }
    }

    pub fn every(mut self, interval: u32) -> Recurrence {
        self.interval = interval.max(1);
        self
    }

    pub fn on_days(mut self, days: Vec<Weekday>) -> Recurrence {
        self.by_day = days.iter().map(|d| weekday_index(*d)).collect();
        self
    }

    pub fn times(mut self, count: u32) -> Recurrence {
        self.count = Some(count);
        self
    }

    pub fn until(mut self, date: NaiveDate) -> Recurrence {
        self.until = Some(date);
        self
    }

    /// Does `day` match the rule? `start` fixes the anchor (its weekday, its day
    /// of month) and the `INTERVAL` phase.
    pub fn matches(&self, start: NaiveDateTime, day: NaiveDate) -> bool {
        if day < start.date() {
            return false;
        }
        if let Some(until) = self.until {
            if day > until {
                return false;
            }
        }
        // DTSTART is always the first instance (RFC 5545), even when BYDAY
        // does not contain its weekday.
        if day == start.date() {
            return true;
        }
        let interval = self.interval.max(1);
        match self.freq {
            Frequency::Daily => {
                let days = day.num_days_from_ce() - start.date().num_days_from_ce();
                days >= 0 && days as u32 % interval == 0
            }
            Frequency::Weekly => {
                let anchor = start.date() - Duration::days(weekday_index(start.weekday()) as i64);
                let weeks = (day - anchor).num_days().div_euclid(7) as u32;
                if weeks % interval != 0 {
                    return false;
                }
                let valid_days: Vec<u8> = self.by_day.iter().copied().filter(|d| *d <= 6).collect();
                if valid_days.is_empty() {
                    day.weekday() == start.weekday()
                } else {
                    valid_days.contains(&weekday_index(day.weekday()))
                }
            }
            Frequency::Monthly => {
                let months = (day.year() * 12 + day.month0() as i32)
                    - (start.year() * 12 + start.month0() as i32);
                if months < 0 || months as u32 % interval != 0 {
                    return false;
                }
                let target = start.day();
                let last = last_day_of_month(day.year(), day.month());
                day.day() == target.min(last)
            }
            Frequency::Yearly => {
                let years = day.year() - start.year();
                years >= 0
                    && years as u32 % interval == 0
                    && day.month() == start.month()
                    && day.day() == start.day()
            }
        }
    }

    /// All start instants inside `[from, to]`, at the anchor's time of day.
    pub fn occurrences(
        &self,
        start: NaiveDateTime,
        from: NaiveDateTime,
        to: NaiveDateTime,
    ) -> Vec<NaiveDateTime> {
        let mut out = Vec::new();
        if to < start || to < from {
            return out;
        }
        let mut day = from.date().max(start.date());
        let last_day = to.date();
        // COUNT in a single pass: count matches before the window once
        // (arithmetically where possible), then increment while walking.
        // The old code rescanned from DTSTART for every occurrence: O(n^2).
        let mut seen: u64 = if self.count.is_some() {
            self.count_matches_before(start, day)
        } else {
            0
        };
        let mut guard = 0;
        while day <= last_day && guard < 200_000 {
            guard += 1;
            if self.matches(start, day) {
                if let Some(count) = self.count {
                    if seen >= count as u64 {
                        break;
                    }
                }
                seen += 1;
                let at = day.and_time(start.time());
                if at >= from && at <= to {
                    out.push(at);
                }
            }
            match day.succ_opt() {
                Some(next) => day = next,
                None => break,
            }
        }
        out
    }

    /// How many occurrences fall in `[start.date(), day)`.
    fn count_matches_before(&self, start: NaiveDateTime, day: NaiveDate) -> u64 {
        if day <= start.date() {
            return 0;
        }
        let interval = self.interval.max(1) as i64;
        let mut count: u64 = match self.freq {
            Frequency::Daily => {
                let days = (day - start.date()).num_days();
                // Matches at offsets 0, interval, 2*interval, ... < days.
                ((days + interval - 1) / interval).max(0) as u64
            }
            Frequency::Weekly => {
                let anchor = start.date() - Duration::days(weekday_index(start.weekday()) as i64);
                let valid: Vec<u8> = self.by_day.iter().copied().filter(|d| *d <= 6).collect();
                let per_week = if valid.is_empty() {
                    1
                } else {
                    let mut days = valid.clone();
                    days.sort_unstable();
                    days.dedup();
                    days.len() as u64
                };
                let total_days = (day - anchor).num_days();
                let full_weeks = total_days.div_euclid(7);
                let active_weeks = (full_weeks + interval - 1) / interval;
                let mut count = (active_weeks.max(0) as u64) * per_week;
                // Partial current week.
                if full_weeks % interval == 0 {
                    let week_start = anchor + Duration::days(full_weeks * 7);
                    let mut cursor = week_start;
                    while cursor < day {
                        if self.matches(start, cursor) {
                            count += 1;
                        }
                        match cursor.succ_opt() {
                            Some(next) => cursor = next,
                            None => break,
                        }
                    }
                }
                // Days before DTSTART in the anchor week were counted in the
                // first full week; subtract matches before the start date.
                let mut cursor = anchor;
                while cursor < start.date() {
                    // matches() is false before start, so check the raw rule.
                    let raw = if valid.is_empty() {
                        cursor.weekday() == start.weekday()
                    } else {
                        valid.contains(&weekday_index(cursor.weekday()))
                    };
                    if raw && count > 0 {
                        count -= 1;
                    }
                    match cursor.succ_opt() {
                        Some(next) => cursor = next,
                        None => break,
                    }
                }
                count
            }
            Frequency::Monthly | Frequency::Yearly => {
                // At most one match per month/year: walk those, not days.
                let mut count = 0u64;
                let mut cursor = start.date();
                let mut guard = 0;
                while cursor < day && guard < 100_000 {
                    guard += 1;
                    if self.matches(start, cursor) {
                        count += 1;
                    }
                    let step = match self.freq {
                        Frequency::Monthly => Duration::days(28 * interval),
                        _ => Duration::days(365 * interval),
                    };
                    // Jump to the same day next period, clamped by matches().
                    let next = cursor + step;
                    // Advance to the first day that could match again: scan
                    // forward at most a month/year boundary window.
                    let mut probe = next;
                    let mut advanced = false;
                    for _ in 0..40 {
                        if probe >= day {
                            break;
                        }
                        if self.matches(start, probe) {
                            cursor = probe;
                            advanced = true;
                            break;
                        }
                        match probe.succ_opt() {
                            Some(n) => probe = n,
                            None => break,
                        }
                    }
                    if !advanced {
                        break;
                    }
                }
                count
            }
        };
        // DTSTART itself is always an occurrence; the arithmetic above may
        // have missed it when BYDAY excludes its weekday.
        if self.freq == Frequency::Weekly
            && !self.by_day.is_empty()
            && !self
                .by_day
                .iter()
                .any(|d| *d == weekday_index(start.weekday()))
        {
            count += 1;
        }
        if let Some(until) = self.until {
            if day > until {
                // Recount bounded by UNTIL (rare, and UNTIL series are finite).
                let mut bounded = 0u64;
                let mut cursor = start.date();
                let mut guard = 0;
                while cursor < day && cursor <= until && guard < 200_000 {
                    guard += 1;
                    if self.matches(start, cursor) {
                        bounded += 1;
                    }
                    match cursor.succ_opt() {
                        Some(next) => cursor = next,
                        None => break,
                    }
                }
                return bounded;
            }
        }
        count
    }

    /// `FREQ=WEEKLY;BYDAY=MO,WE;INTERVAL=2` — the storage form used by imports.
    pub fn to_rrule(&self) -> String {
        let mut text = format!("FREQ={:?}", self.freq).to_uppercase();
        if self.interval > 1 {
            text.push_str(&format!(";INTERVAL={}", self.interval));
        }
        if !self.by_day.is_empty() {
            let days: Vec<&str> = self
                .by_day
                .iter()
                .filter(|d| **d <= 6)
                .map(|d| match d {
                    0 => "MO",
                    1 => "TU",
                    2 => "WE",
                    3 => "TH",
                    4 => "FR",
                    5 => "SA",
                    _ => "SU",
                })
                .collect();
            text.push_str(&format!(";BYDAY={}", days.join(",")));
        }
        if let Some(count) = self.count {
            text.push_str(&format!(";COUNT={count}"));
        }
        if let Some(until) = self.until {
            text.push_str(&format!(";UNTIL={}", until.format("%Y%m%d")));
        }
        text
    }

    /// A short, human readable summary ("every 2 weeks on Monday, Wednesday").
    pub fn describe(&self) -> String {
        let each = |unit: &str| {
            if self.interval == 1 {
                format!("Every {unit}")
            } else {
                format!("Every {} {unit}s", self.interval)
            }
        };
        let mut text = match self.freq {
            Frequency::Daily => each("day"),
            Frequency::Weekly => each("week"),
            Frequency::Monthly => each("month"),
            Frequency::Yearly => each("year"),
        };
        if self.freq == Frequency::Weekly && !self.by_day.is_empty() {
            let names: Vec<&str> = self
                .by_day
                .iter()
                .filter(|d| **d <= 6)
                .map(|d| weekday_name(self.by_day_index(*d)))
                .collect();
            text.push_str(&format!(" on {}", names.join(", ")));
        }
        if let Some(count) = self.count {
            text.push_str(&format!(", {count} times"));
        }
        text
    }

    fn by_day_index(&self, value: u8) -> Weekday {
        match value % 7 {
            0 => Weekday::Mon,
            1 => Weekday::Tue,
            2 => Weekday::Wed,
            3 => Weekday::Thu,
            4 => Weekday::Fri,
            5 => Weekday::Sat,
            _ => Weekday::Sun,
        }
    }
}

pub fn weekday_index(day: Weekday) -> u8 {
    match day {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => 6,
    }
}

pub fn weekday_name(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

pub fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let first_next = NaiveDate::from_ymd_opt(next_year, next_month, 1);
    match first_next {
        Some(date) => (date - Duration::days(1)).day(),
        None => 28,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(y: i32, m: u32, d: u32, h: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, 0, 0)
            .unwrap()
    }

    #[test]
    fn daily_with_interval() {
        let rule = Recurrence::daily().every(3);
        let start = dt(2026, 3, 1, 9);
        let found = rule.occurrences(start, dt(2026, 3, 1, 0), dt(2026, 3, 10, 23));
        assert_eq!(found.len(), 4); // 1, 4, 7, 10
        assert_eq!(found[1], dt(2026, 3, 4, 9));
    }

    #[test]
    fn weekly_by_day() {
        let rule = Recurrence::weekly().on_days(vec![Weekday::Mon, Weekday::Wed]);
        let start = dt(2026, 3, 2, 8); // a Monday
        let found = rule.occurrences(start, dt(2026, 3, 2, 0), dt(2026, 3, 15, 23));
        assert_eq!(found.len(), 4); // Mon 2, Wed 4, Mon 9, Wed 11
    }

    #[test]
    fn weekly_every_other_week() {
        let rule = Recurrence::weekly().every(2);
        let start = dt(2026, 3, 2, 8);
        let found = rule.occurrences(start, dt(2026, 3, 2, 0), dt(2026, 3, 31, 23));
        assert_eq!(found.len(), 3); // 2, 16, 30
    }

    #[test]
    fn monthly_clamps_short_months() {
        let rule = Recurrence::monthly();
        let start = dt(2026, 1, 31, 12);
        let found = rule.occurrences(start, dt(2026, 1, 1, 0), dt(2026, 4, 30, 23));
        assert_eq!(found.len(), 4);
        assert_eq!(found[1], dt(2026, 2, 28, 12));
    }

    #[test]
    fn count_stops_the_series() {
        let rule = Recurrence::daily().times(2);
        let start = dt(2026, 3, 1, 9);
        let found = rule.occurrences(start, dt(2026, 3, 1, 0), dt(2026, 3, 31, 23));
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn until_bounds_the_series() {
        let rule = Recurrence::daily().until(NaiveDate::from_ymd_opt(2026, 3, 3).unwrap());
        let start = dt(2026, 3, 1, 9);
        let found = rule.occurrences(start, dt(2026, 3, 1, 0), dt(2026, 3, 10, 23));
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn rrule_roundtrip_text() {
        let rule = Recurrence::weekly()
            .every(2)
            .on_days(vec![Weekday::Mon, Weekday::Wed]);
        assert_eq!(rule.to_rrule(), "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE");
    }

    #[test]
    fn count_with_old_start_and_byday_anchor() {
        // DTSTART is a Wednesday, BYDAY=MO: DTSTART still counts first.
        let rule = Recurrence::weekly().on_days(vec![Weekday::Mon]).times(3);
        let start = dt(2026, 3, 4, 9); // Wednesday
        let found = rule.occurrences(start, dt(2026, 3, 1, 0), dt(2026, 4, 30, 23));
        assert_eq!(
            found,
            vec![dt(2026, 3, 4, 9), dt(2026, 3, 9, 9), dt(2026, 3, 16, 9)]
        );
        // Window far into a counted daily series: single-pass counting.
        let daily = Recurrence::daily().times(10);
        let start = dt(2020, 1, 1, 9);
        assert!(daily
            .occurrences(start, dt(2026, 1, 1, 0), dt(2026, 12, 31, 23))
            .is_empty());
        let found = daily.occurrences(start, dt(2020, 1, 5, 0), dt(2020, 1, 31, 23));
        assert_eq!(found.len(), 6); // Jan 5..=10
    }

    #[test]
    fn invalid_by_day_is_ignored_not_remapped() {
        let mut rule = Recurrence::weekly();
        rule.by_day = vec![9];
        assert_eq!(rule.to_rrule(), "FREQ=WEEKLY;BYDAY=");
        let start = dt(2026, 3, 2, 9); // Monday
        let found = rule.occurrences(start, dt(2026, 3, 2, 0), dt(2026, 3, 16, 23));
        assert_eq!(found.len(), 3);
    }
}
