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
        let interval = self.interval.max(1);
        match self.freq {
            Frequency::Daily => {
                let days = day.num_days_from_ce() - start.date().num_days_from_ce();
                days >= 0 && days as u32 % interval == 0
            }
            Frequency::Weekly => {
                let anchor = start.date() - Duration::days(weekday_index(start.weekday()) as i64);
                let weeks =
                    (day - anchor).num_days().div_euclid(7) as u32;
                if weeks % interval != 0 {
                    return false;
                }
                if self.by_day.is_empty() {
                    day.weekday() == start.weekday()
                } else {
                    self.by_day.contains(&weekday_index(day.weekday()))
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
        // Hard stop against pathological windows (year 10000 and so on).
        let mut guard = 0;
        while day <= last_day && guard < 200_000 {
            guard += 1;
            if self.matches(start, day) {
                let at = day.and_time(start.time());
                if at >= from && at <= to {
                    if let Some(count) = self.count {
                        if self.occurrence_index(start, at) >= count as i64 {
                            break;
                        }
                    }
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

    /// Zero-based position of `at` in the series, used for `COUNT`.
    fn occurrence_index(&self, start: NaiveDateTime, at: NaiveDateTime) -> i64 {
        let mut day = start.date();
        let target = at.date();
        let mut index = -1;
        let mut guard = 0;
        while day <= target && guard < 200_000 {
            guard += 1;
            if self.matches(start, day) {
                index += 1;
                if day == target {
                    return index;
                }
            }
            match day.succ_opt() {
                Some(next) => day = next,
                None => break,
            }
        }
        index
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
                .map(|d| match d % 7 {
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
        let rule = Recurrence::weekly().every(2).on_days(vec![Weekday::Mon, Weekday::Wed]);
        assert_eq!(rule.to_rrule(), "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE");
    }
}
