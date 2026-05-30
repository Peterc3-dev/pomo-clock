use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub start: DateTime<Local>,
    pub end: DateTime<Local>,
    pub phase: String,
    pub duration_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DayStats {
    pub date: String,
    pub pomodoros: u32,
    pub total_work_secs: u64,
    pub sessions: Vec<SessionRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StatsData {
    pub days: HashMap<String, DayStats>,
    pub all_time_pomodoros: u32,
    pub all_time_work_secs: u64,
    pub best_streak: u32,
}

impl StatsData {
    fn stats_path() -> PathBuf {
        let base = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join(".pomo-clock");
        let _ = fs::create_dir_all(&dir);
        dir.join("stats.json")
    }

    pub fn load() -> Self {
        let path = Self::stats_path();
        if path.exists() {
            let data = fs::read_to_string(&path).unwrap_or_default();
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            Self::default()
        }
    }

    pub fn save(&self) {
        let path = Self::stats_path();
        if let Ok(data) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, data);
        }
    }

    pub fn record_pomodoro(
        &mut self,
        start: DateTime<Local>,
        end: DateTime<Local>,
        duration_secs: u64,
    ) {
        let date_key = end.format("%Y-%m-%d").to_string();
        let day = self
            .days
            .entry(date_key.clone())
            .or_insert_with(|| DayStats {
                date: date_key,
                ..Default::default()
            });

        day.pomodoros += 1;
        day.total_work_secs += duration_secs;
        day.sessions.push(SessionRecord {
            start,
            end,
            phase: "WORK".to_string(),
            duration_secs,
        });

        self.all_time_pomodoros += 1;
        self.all_time_work_secs += duration_secs;

        // Recalculate best streak
        let streak = self.current_streak();
        if streak > self.best_streak {
            self.best_streak = streak;
        }

        self.save();
    }

    pub fn today_pomodoros(&self) -> u32 {
        let today = Local::now().format("%Y-%m-%d").to_string();
        self.days.get(&today).map(|d| d.pomodoros).unwrap_or(0)
    }

    pub fn today_work_secs(&self) -> u64 {
        let today = Local::now().format("%Y-%m-%d").to_string();
        self.days
            .get(&today)
            .map(|d| d.total_work_secs)
            .unwrap_or(0)
    }

    pub fn today_sessions(&self) -> Vec<SessionRecord> {
        let today = Local::now().format("%Y-%m-%d").to_string();
        self.days
            .get(&today)
            .map(|d| d.sessions.clone())
            .unwrap_or_default()
    }

    pub fn current_streak(&self) -> u32 {
        let today = Local::now().date_naive();
        let mut streak = 0u32;
        let mut check_date = today;

        loop {
            let key = check_date.format("%Y-%m-%d").to_string();
            match self.days.get(&key) {
                Some(day) if day.pomodoros >= 4 => {
                    streak += 1;
                    check_date = check_date.pred_opt().unwrap_or(check_date);
                }
                _ => break,
            }
        }

        streak
    }

    pub fn week_daily_totals(&self) -> Vec<(String, u32)> {
        let today = Local::now().date_naive();
        let mut result = Vec::new();
        for i in (0..7).rev() {
            let date = today - chrono::Duration::days(i);
            let key = date.format("%Y-%m-%d").to_string();
            let short = date.format("%a").to_string();
            let count = self.days.get(&key).map(|d| d.pomodoros).unwrap_or(0);
            result.push((short, count));
        }
        result
    }

    pub fn all_time_hours(&self) -> f64 {
        self.all_time_work_secs as f64 / 3600.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn day_with(date: chrono::NaiveDate, pomodoros: u32) -> DayStats {
        DayStats {
            date: date.format("%Y-%m-%d").to_string(),
            pomodoros,
            total_work_secs: pomodoros as u64 * 1500,
            sessions: Vec::new(),
        }
    }

    fn insert_day(stats: &mut StatsData, date: chrono::NaiveDate, pomodoros: u32) {
        stats.days.insert(
            date.format("%Y-%m-%d").to_string(),
            day_with(date, pomodoros),
        );
    }

    #[test]
    fn all_time_hours_converts_seconds() {
        let stats = StatsData {
            all_time_work_secs: 5400, // 1.5 h
            ..Default::default()
        };
        assert!((stats.all_time_hours() - 1.5).abs() < 1e-9);
    }

    #[test]
    fn current_streak_counts_consecutive_qualifying_days() {
        let today = Local::now().date_naive();
        let mut stats = StatsData::default();
        insert_day(&mut stats, today, 4);
        insert_day(&mut stats, today - Duration::days(1), 5);
        insert_day(&mut stats, today - Duration::days(2), 4);
        // gap: day 3 missing -> streak stops at 3
        insert_day(&mut stats, today - Duration::days(4), 4);
        assert_eq!(stats.current_streak(), 3);
    }

    #[test]
    fn current_streak_requires_four_pomodoros() {
        let today = Local::now().date_naive();
        let mut stats = StatsData::default();
        insert_day(&mut stats, today, 3); // below threshold
        assert_eq!(stats.current_streak(), 0);
    }

    #[test]
    fn week_daily_totals_returns_seven_days_in_order() {
        let today = Local::now().date_naive();
        let mut stats = StatsData::default();
        insert_day(&mut stats, today, 2);
        let totals = stats.week_daily_totals();
        assert_eq!(totals.len(), 7);
        // Last entry corresponds to today.
        assert_eq!(totals[6].1, 2);
        // Earlier (empty) days are zero.
        assert_eq!(totals[0].1, 0);
    }

    #[test]
    fn today_pomodoros_reads_current_date_bucket() {
        let today = Local::now().date_naive();
        let mut stats = StatsData::default();
        insert_day(&mut stats, today, 7);
        assert_eq!(stats.today_pomodoros(), 7);
    }
}
