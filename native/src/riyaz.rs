//! Riyaz tracker (riyaz.js): seconds practised per local day, a daily goal
//! and the streak of days that met it. Local only: no other devices.

use chrono::{Datelike, Duration, Local, NaiveDate};
use serde_json::Value;

use crate::store::Store;

const DAY_PREFIX: &str = "lehra_riyaz_";
const GOAL_KEY: &str = "lehra_riyaz_goal_min";
const GOAL_AT_KEY: &str = "lehra_riyaz_goal_at";
pub const DEFAULT_GOAL_MIN: u32 = 15;

pub fn day_key(d: NaiveDate) -> String {
    format!("{DAY_PREFIX}{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn parse_day(key: &str) -> Option<NaiveDate> {
    let rest = key.strip_prefix(DAY_PREFIX)?;
    if rest.len() != 10 {
        return None;
    }
    NaiveDate::parse_from_str(rest, "%Y-%m-%d").ok()
}

/// Seconds logged on day `d`.
pub fn saved_seconds(store: &Store, d: NaiveDate) -> u64 {
    store.get_f64(&day_key(d)).map(|v| v.max(0.0) as u64).unwrap_or(0)
}

pub fn goal_minutes(store: &Store) -> u32 {
    match store.get_f64(GOAL_KEY) {
        Some(v) if v >= 1.0 => v as u32,
        _ => DEFAULT_GOAL_MIN,
    }
}

pub fn set_goal(store: &mut Store, minutes: u32) {
    let v = minutes.clamp(1, 600);
    store.set(GOAL_KEY, Value::from(v));
    store.set(GOAL_AT_KEY, Value::from(chrono::Utc::now().timestamp_millis()));
}

pub fn add_seconds(store: &mut Store, seconds: u64) {
    if seconds == 0 {
        return;
    }
    let key = day_key(today());
    let current = store.get_f64(&key).unwrap_or(0.0).max(0.0) as u64;
    store.set(key, Value::from(current + seconds));
}

/// Consecutive days ending today whose practice met the goal; today only
/// counts once met.
pub fn streak(seconds_on: impl Fn(NaiveDate) -> u64, goal_secs: u64, today: NaiveDate) -> u32 {
    let goal = goal_secs.max(1);
    let mut d = today;
    if seconds_on(d) < goal {
        d -= Duration::days(1);
    }
    let mut n = 0;
    while n < 3660 && seconds_on(d) >= goal {
        n += 1;
        d -= Duration::days(1);
    }
    n
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Summary {
    pub today: u64,
    pub week: u64,
    pub total: u64,
    pub days: u32,
    pub goal_secs: u64,
    pub streak: u32,
}

/// The practice so far; `running` = the session still playing (seconds).
pub fn summary(store: &Store, running: u64) -> Summary {
    let now = today();
    let on = |d: NaiveDate| saved_seconds(store, d) + if d == now { running } else { 0 };
    let goal_secs = goal_minutes(store) as u64 * 60;
    let week = (0..7).map(|i| on(now - Duration::days(i))).sum();
    let mut total = 0;
    let mut days = 0;
    for (k, v) in store.entries() {
        if parse_day(k).is_some() {
            let s = match v {
                Value::Number(n) => n.as_f64().unwrap_or(0.0),
                Value::String(s) => s.parse().unwrap_or(0.0),
                _ => 0.0,
            };
            if s > 0.0 {
                total += s as u64;
                days += 1;
            }
        }
    }
    let today_saved = saved_seconds(store, now);
    if running > 0 {
        total += running;
        if today_saved == 0 {
            days += 1;
        }
    }
    Summary { today: on(now), week, total, days, goal_secs, streak: streak(on, goal_secs, now) }
}

/// The last seven days, oldest first: (short weekday, long weekday, seconds, is today).
pub fn last_week(store: &Store, running: u64) -> Vec<(String, String, u64, bool)> {
    let now = today();
    (0..7)
        .rev()
        .map(|i| {
            let d = now - Duration::days(i);
            let secs = saved_seconds(store, d) + if i == 0 { running } else { 0 };
            (d.format("%a").to_string(), d.format("%A").to_string(), secs, i == 0)
        })
        .collect()
}

/// 45 → "45 s", 150 → "3 min", 4500 → "1 h 15 min".
pub fn format_practice(secs: u64) -> String {
    if secs < 60 {
        return format!("{secs} s");
    }
    let mins = ((secs as f64) / 60.0).round() as u64;
    if mins < 60 {
        return format!("{mins} min");
    }
    if mins % 60 != 0 {
        format!("{} h {} min", mins / 60, mins % 60)
    } else {
        format!("{} h", mins / 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(format_practice(45), "45 s");
        assert_eq!(format_practice(150), "3 min");
        assert_eq!(format_practice(4500), "1 h 15 min");
        assert_eq!(format_practice(7200), "2 h");
    }

    #[test]
    fn streak_counts_back_from_today() {
        let t = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
        let met = |d: NaiveDate| if d.day() >= 7 && d.day() <= 9 { 900 } else { 0 };
        assert_eq!(streak(met, 900, t), 3); // today not met yet: counts to yesterday
        let met2 = |d: NaiveDate| if d.day() >= 8 { 900 } else { 0 };
        assert_eq!(streak(met2, 900, t), 3);
    }

    #[test]
    fn summary_counts_days() {
        let mut s = Store::memory();
        add_seconds(&mut s, 120);
        s.set(day_key(today() - Duration::days(1)), Value::from(600));
        let sum = summary(&s, 30);
        assert_eq!(sum.today, 150);
        assert_eq!(sum.total, 750);
        assert_eq!(sum.days, 2);
        assert_eq!(sum.week, 750);
    }
}
