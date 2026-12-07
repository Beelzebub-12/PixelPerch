//! Screen time: how long each app was in front, for the last days. Only
//! counted while its tab is on, and only kept in `data\screentime.json`.

pub mod panel;
pub mod watch;

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

/// Days shown, with today; and kept.
pub const DAYS: i64 = 7;
const KEPT: usize = 14;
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

    /// Days furthest from today go first, once there are too many. Not simply
    /// the old ones: a PC that starts with a wrong date would lose them all.
    pub fn forget(&mut self, today: i64) {
        if self.days.len() <= KEPT {
            return;
        }
        while self.days.len() > KEPT
            && let Some(far) = self.days.keys().copied().max_by_key(|d| (d - today).abs())
        {
            self.days.remove(&far);
        }
        let days = &self.days;
        self.exes.retain(|name, _| days.values().any(|apps| apps.contains_key(name)));
    }

    pub fn total(&self, days: RangeInclusive<i64>) -> u64 {
        self.days.range(days).flat_map(|(_, apps)| apps.values()).sum()
    }

    /// The apps of some days, the most used first.
    pub fn apps(&self, days: RangeInclusive<i64>) -> Vec<(String, u64)> {
        let mut sums: BTreeMap<&str, u64> = BTreeMap::new();
        for (_, apps) in self.days.range(days) {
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

    /// How many of the days anything was counted on.
    pub fn used_days(&self, days: RangeInclusive<i64>) -> usize {
        self.days.range(days).count()
    }
}

/// Today and the days before it that are shown.
pub fn week(today: i64) -> RangeInclusive<i64> {
    today - DAYS + 1..=today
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
        assert_eq!(l.apps(101..=101), [("b".to_string(), 7), ("a".into(), 2)]);
        assert_eq!((l.total(101..=101), l.total(week(101)), l.total(99..=99)), (9, 14, 0));
        assert_eq!(l.apps(week(101))[0], ("a".to_string(), 7));
    }

    #[test]
    fn the_oldest_days_and_their_apps_are_forgotten() {
        let mut l = Log::default();
        l.add(100, &app("old"), 5);
        for d in 101..=100 + KEPT as i64 {
            l.add(d, &app("new"), 5);
        }
        assert_eq!((l.days.len(), l.exe("old"), l.exe("new")), (KEPT, None, Some("C:/new.exe")));
        assert_eq!(l.used_days(week(114)), DAYS as usize);
        assert_eq!(l.total(week(114)), 35);
    }

    #[test]
    fn a_wrong_date_for_a_while_costs_nothing() {
        let mut l = Log::default();
        (100..107).for_each(|d| l.add(d, &app("a"), 5));
        l.add(1, &app("a"), 5);
        l.add(9000, &app("a"), 5);
        assert_eq!(l.total(week(106)), 35);
        // And those days are the first to go.
        (107..113).for_each(|d| l.add(d, &app("a"), 5));
        assert!(!l.days.contains_key(&9000) && l.days.contains_key(&100));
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
