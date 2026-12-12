//! A calendar that answers instantly.
//!
//! The Windows calendar is a web view: opening a month costs a network round
//! trip and a browser engine. This one keeps every event in a local JSON file,
//! indexes occurrences by day when the file changes, and answers month/agenda
//! queries by walking a `BTreeMap`. Typical queries are microseconds, which is
//! what makes keyboard-first entry (type a sentence, press Enter) feel instant.
//!
//! On top of that it understands natural language in Italian and English, keeps
//! reminders separate from events, and schedules alarms in a heap so the daemon
//! sleeps exactly until the next one is due.

pub mod alarm;
pub mod model;
pub mod nlp;
pub mod recur;
pub mod store;

pub use alarm::{AlarmScheduler, FiredAlarm};
pub use model::{Alarm, Event, Occurrence, Reminder};
pub use nlp::{parse_quick_add, QuickAdd};
pub use recur::{Frequency, Recurrence};
pub use store::CalendarStore;
