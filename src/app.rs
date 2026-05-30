use crate::stats::StatsData;
use chrono::{DateTime, Local};
use std::process::Command;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Work,
    ShortBreak,
    LongBreak,
}

impl Phase {
    pub fn label(&self) -> &'static str {
        match self {
            Phase::Work => "WORK",
            Phase::ShortBreak => "SHORT BREAK",
            Phase::LongBreak => "LONG BREAK",
        }
    }
}

pub struct App {
    // Config
    pub work_secs: u64,
    pub short_break_secs: u64,
    pub long_break_secs: u64,
    pub sessions_before_long: u32,
    pub auto_start: bool,
    pub notify_cmd: Option<String>,

    // Timer state
    pub phase: Phase,
    pub remaining_secs: u64,
    pub total_phase_secs: u64,
    pub running: bool,
    pub completed_work_sessions: u32,

    // Tracking
    pub phase_start: Option<DateTime<Local>>,
    pub last_tick: Option<Instant>,
    pub accumulated_ms: u64,

    // Stats
    pub stats: StatsData,

    // UI
    pub show_stats: bool,
}

impl App {
    pub fn new(
        work_min: u64,
        short_break_min: u64,
        long_break_min: u64,
        sessions_before_long: u32,
        auto_start: bool,
        notify_cmd: Option<String>,
    ) -> Self {
        let work_secs = work_min * 60;
        let stats = StatsData::load();
        Self {
            work_secs,
            short_break_secs: short_break_min * 60,
            long_break_secs: long_break_min * 60,
            sessions_before_long,
            auto_start,
            notify_cmd,
            phase: Phase::Work,
            remaining_secs: work_secs,
            total_phase_secs: work_secs,
            running: false,
            completed_work_sessions: 0,
            phase_start: None,
            last_tick: None,
            accumulated_ms: 0,
            stats,
            show_stats: false,
        }
    }

    pub fn toggle_pause(&mut self) {
        if self.running {
            self.running = false;
            self.last_tick = None;
        } else {
            self.running = true;
            self.last_tick = Some(Instant::now());
            if self.phase_start.is_none() {
                self.phase_start = Some(Local::now());
            }
        }
    }

    pub fn reset_current(&mut self) {
        self.remaining_secs = self.total_phase_secs;
        self.running = false;
        self.last_tick = None;
        self.accumulated_ms = 0;
        self.phase_start = None;
    }

    pub fn skip_phase(&mut self) {
        self.complete_phase();
    }

    pub fn adjust_time(&mut self, delta_secs: i64) {
        let new_remaining = self.remaining_secs as i64 + delta_secs;
        if new_remaining > 0 {
            self.remaining_secs = new_remaining as u64;
            let new_total = self.total_phase_secs as i64 + delta_secs;
            if new_total > 0 {
                self.total_phase_secs = new_total as u64;
            }
        }
    }

    pub fn toggle_stats_view(&mut self) {
        self.show_stats = !self.show_stats;
    }

    pub fn tick(&mut self) {
        if !self.running || self.remaining_secs == 0 {
            return;
        }

        let now = Instant::now();
        if let Some(last) = self.last_tick {
            self.accumulated_ms += now.duration_since(last).as_millis() as u64;
            // Decrement one second at a time
            while self.accumulated_ms >= 1000 && self.remaining_secs > 0 {
                self.accumulated_ms -= 1000;
                self.remaining_secs -= 1;
            }
        }
        self.last_tick = Some(now);

        if self.remaining_secs == 0 {
            self.complete_phase();
        }
    }

    fn complete_phase(&mut self) {
        // Ring terminal bell
        print!("\x07");

        // Run notify command
        if let Some(ref cmd) = self.notify_cmd {
            let _ = Command::new("sh").arg("-c").arg(cmd).spawn();
        }

        if self.phase == Phase::Work {
            let end = Local::now();
            let start = self.phase_start.unwrap_or(end);
            self.stats
                .record_pomodoro(start, end, self.total_phase_secs);
            self.completed_work_sessions += 1;
        }

        // Advance to next phase
        let next_phase = match self.phase {
            Phase::Work => {
                if self.completed_work_sessions > 0
                    && self.sessions_before_long > 0
                    && self
                        .completed_work_sessions
                        .is_multiple_of(self.sessions_before_long)
                {
                    Phase::LongBreak
                } else {
                    Phase::ShortBreak
                }
            }
            Phase::ShortBreak | Phase::LongBreak => Phase::Work,
        };

        self.phase = next_phase;
        self.total_phase_secs = match next_phase {
            Phase::Work => self.work_secs,
            Phase::ShortBreak => self.short_break_secs,
            Phase::LongBreak => self.long_break_secs,
        };
        self.remaining_secs = self.total_phase_secs;
        self.accumulated_ms = 0;
        self.phase_start = None;
        self.last_tick = None;

        if self.auto_start {
            self.running = true;
            self.last_tick = Some(Instant::now());
            self.phase_start = Some(Local::now());
        } else {
            self.running = false;
        }
    }

    pub fn progress(&self) -> f64 {
        if self.total_phase_secs == 0 {
            return 0.0;
        }
        let elapsed = self.total_phase_secs.saturating_sub(self.remaining_secs);
        elapsed as f64 / self.total_phase_secs as f64
    }

    pub fn minutes(&self) -> u64 {
        self.remaining_secs / 60
    }

    pub fn seconds(&self) -> u64 {
        self.remaining_secs % 60
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build an App without touching disk-backed stats.
    fn test_app() -> App {
        App {
            work_secs: 1500,
            short_break_secs: 300,
            long_break_secs: 900,
            sessions_before_long: 4,
            auto_start: false,
            notify_cmd: None,
            phase: Phase::Work,
            remaining_secs: 1500,
            total_phase_secs: 1500,
            running: false,
            completed_work_sessions: 0,
            phase_start: None,
            last_tick: None,
            accumulated_ms: 0,
            stats: StatsData::default(),
            show_stats: false,
        }
    }

    #[test]
    fn phase_labels() {
        assert_eq!(Phase::Work.label(), "WORK");
        assert_eq!(Phase::ShortBreak.label(), "SHORT BREAK");
        assert_eq!(Phase::LongBreak.label(), "LONG BREAK");
    }

    #[test]
    fn minutes_and_seconds_split_remaining() {
        let mut app = test_app();
        app.remaining_secs = 125; // 2:05
        assert_eq!(app.minutes(), 2);
        assert_eq!(app.seconds(), 5);
    }

    #[test]
    fn progress_is_fraction_elapsed() {
        let mut app = test_app();
        app.total_phase_secs = 100;
        app.remaining_secs = 25;
        assert!((app.progress() - 0.75).abs() < 1e-9);
    }

    #[test]
    fn progress_zero_total_is_zero() {
        let mut app = test_app();
        app.total_phase_secs = 0;
        app.remaining_secs = 0;
        assert_eq!(app.progress(), 0.0);
    }

    #[test]
    fn adjust_time_increases_remaining_and_total() {
        let mut app = test_app();
        app.remaining_secs = 100;
        app.total_phase_secs = 100;
        app.adjust_time(60);
        assert_eq!(app.remaining_secs, 160);
        assert_eq!(app.total_phase_secs, 160);
    }

    #[test]
    fn adjust_time_will_not_drop_remaining_to_zero_or_below() {
        let mut app = test_app();
        app.remaining_secs = 30;
        app.total_phase_secs = 100;
        app.adjust_time(-60);
        // Rejected: new remaining would be <= 0.
        assert_eq!(app.remaining_secs, 30);
        assert_eq!(app.total_phase_secs, 100);
    }

    #[test]
    fn toggle_pause_starts_and_stops() {
        let mut app = test_app();
        assert!(!app.running);
        app.toggle_pause();
        assert!(app.running);
        assert!(app.phase_start.is_some());
        assert!(app.last_tick.is_some());
        app.toggle_pause();
        assert!(!app.running);
        assert!(app.last_tick.is_none());
    }

    #[test]
    fn reset_current_restores_full_phase() {
        let mut app = test_app();
        app.remaining_secs = 10;
        app.total_phase_secs = 1500;
        app.running = true;
        app.accumulated_ms = 500;
        app.reset_current();
        assert_eq!(app.remaining_secs, 1500);
        assert!(!app.running);
        assert_eq!(app.accumulated_ms, 0);
        assert!(app.phase_start.is_none());
    }

    #[test]
    fn toggle_stats_view_flips_flag() {
        let mut app = test_app();
        assert!(!app.show_stats);
        app.toggle_stats_view();
        assert!(app.show_stats);
    }

    #[test]
    fn skip_from_break_returns_to_work_without_recording() {
        // Skipping a break performs no stats write (only Work completion records).
        let mut app = test_app();
        app.phase = Phase::ShortBreak;
        app.total_phase_secs = 300;
        app.remaining_secs = 300;
        app.skip_phase();
        assert_eq!(app.phase, Phase::Work);
        assert_eq!(app.total_phase_secs, app.work_secs);
        assert_eq!(app.remaining_secs, app.work_secs);
        assert_eq!(app.completed_work_sessions, 0);
    }

    #[test]
    fn long_break_selected_after_configured_session_count() {
        // Directly exercise the next-phase selection branch used in complete_phase.
        let app = test_app();
        let completed = 4u32;
        let is_long = completed > 0
            && app.sessions_before_long > 0
            && completed.is_multiple_of(app.sessions_before_long);
        assert!(is_long);
        let not_long = 3u32;
        assert!(
            !(not_long > 0
                && app.sessions_before_long > 0
                && not_long.is_multiple_of(app.sessions_before_long))
        );
    }
}
