//! Screen time: how long each app was in front, for the last week. Only
//! counted while its tab is on, and only kept in `data\screentime.json`.

pub mod panel;
pub mod watch;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Days shown and kept, with today.
pub const DAYS: i64 = 7;
const MINUTE: u64 = 60_000;

/// An app in front.
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    pub exe: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    /// Per day (its number) and app: milliseconds in front.
    days: BTreeMap<i64, BTreeMap<String, u64>>,
    /// Where each app's program is, for its icon. Not what an app is known
    /// by: many are in another folder after every update.
    exes: BTreeMap<String, String>,
}

impl Log {
    pub fn add(&mut self, day: i64, app: &App, ms: u64) {
        *self.days.entry(day).or_default().entry(app.name.clone()).or_default() += ms;
        if self.exes.get(&app.name) != Some(&app.exe) {
            self.exes.insert(app.name.clone(), app.exe.clone());
        }
        self.forget(day);
    }

    /// Only the last week stays, and nothing of a clock that was wrong. A day
    /// ahead is right after a flight to the west.
    pub fn forget(&mut self, today: i64) {
        let kept = |d: i64| d > today - DAYS && d <= today + 1;
        if self.days.keys().all(|d| kept(*d)) {
            return;
        }
        self.days.retain(|d, _| kept(*d));
        let days = &self.days;
        self.exes.retain(|name, _| days.values().any(|apps| apps.contains_key(name)));
    }

    /// On a day, or on all of them.
    pub fn total(&self, day: Option<i64>) -> u64 {
        self.apps(day).iter().map(|(_, ms)| ms).sum()
    }

    /// The apps of a day or of all of them, the most used first.
    pub fn apps(&self, day: Option<i64>) -> Vec<(String, u64)> {
        let mut sums: BTreeMap<&str, u64> = BTreeMap::new();
        for (_, apps) in self.days.iter().filter(|(d, _)| day.is_none_or(|only| only == **d)) {
            for (name, ms) in apps {
                *sums.entry(name).or_default() += ms;
            }
        }
        let mut out: Vec<(String, u64)> = sums.into_iter().map(|(n, ms)| (n.to_string(), ms)).collect();
        out.sort_by(|a, b| b.1.cmp(&a.1));
        out
    }

    pub fn exe(&self, name: &str) -> Option<&str> {
        self.exes.get(name).map(String::as_str)
    }

    /// Days anything was counted on.
    pub fn used_days(&self) -> usize {
        self.days.len()
    }
}

/// "2 h 5 min", "12 min", "under 1 min", "0 min".
pub fn time_text(ms: u64) -> String {
    let m = ms / MINUTE;
    match (m / 60, m % 60) {
        (0, 0) if ms == 0 => "0 min".into(),
        (0, 0) => "under 1 min".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> App {
        App { name: name.into(), exe: format!("C:/{name}.exe") }
    }

    #[test]
    fn times_add_up_per_day_and_over_the_week() {
        let mut l = Log::default();
        l.add(100, &app("a"), 5);
        l.add(101, &app("b"), 7);
        l.add(101, &app("a"), 1);
        l.add(101, &app("a"), 1);
        assert_eq!(l.apps(Some(101)), [("b".to_string(), 7), ("a".into(), 2)]);
        assert_eq!((l.total(Some(101)), l.total(None), l.total(Some(99))), (9, 14, 0));
        assert_eq!(l.apps(None)[0], ("a".to_string(), 7));
    }

    #[test]
    fn older_days_and_their_apps_are_forgotten() {
        let mut l = Log::default();
        l.add(100, &app("old"), 5);
        l.add(106, &app("new"), 5);
        assert_eq!(l.used_days(), 2);
        l.add(107, &app("new"), 5);
        assert_eq!((l.used_days(), l.exe("old"), l.exe("new")), (2, None, Some("C:/new.exe")));
        // The clock was a year ahead for a while.
        l.add(50, &app("new"), 5);
        assert_eq!(l.used_days(), 1);
        l.add(49, &app("new"), 5);
        assert_eq!(l.used_days(), 2);
    }

    #[test]
    fn the_kept_file_reads_back() {
        let mut l = Log::default();
        l.add(100, &app("a"), 5);
        let text = serde_json::to_string(&l).unwrap();
        assert_eq!(serde_json::from_str::<Log>(&text).unwrap(), l);
        assert_eq!(serde_json::from_str::<Log>("{}").unwrap(), Log::default());
    }

    #[test]
    fn times_are_short() {
        let t = |m: u64| time_text(m * MINUTE);
        assert_eq!([t(0), time_text(5), t(12), t(60), t(125)], ["0 min", "under 1 min", "12 min", "1 h", "2 h 5 min"]);
    }
}
