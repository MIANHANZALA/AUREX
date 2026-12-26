//! Deterministic policy helpers for download scheduling.

use chrono::{NaiveTime, Timelike};
use thiserror::Error;

use crate::models::scheduler::SchedulerConfig;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SchedulerError {
    #[error("invalid scheduler time '{0}'; expected HH:MM in 24-hour time")]
    InvalidTime(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleDecision {
    pub within_window: bool,
    /// `None` means uncapped; `Some(0)` means transfers should be held.
    pub speed_limit_bytes_per_second: Option<u64>,
    pub should_auto_start: bool,
    pub should_retry_failed: bool,
}

/// Evaluates scheduler settings at a local wall-clock time.
/// Windows that cross midnight (for example 22:00–06:00) are supported.
pub fn evaluate(
    config: &SchedulerConfig,
    now: NaiveTime,
) -> Result<ScheduleDecision, SchedulerError> {
    if !config.enabled {
        return Ok(ScheduleDecision {
            within_window: true,
            speed_limit_bytes_per_second: None,
            should_auto_start: false,
            should_retry_failed: false,
        });
    }
    let start = parse_time(&config.start_time)?;
    let stop = parse_time(&config.stop_time)?;
    let within_window = if start == stop {
        true
    } else if start < stop {
        now >= start && now < stop
    } else {
        now >= start || now < stop
    };
    let uncapped = config.nightly_uncapped && crosses_midnight(start, stop) && !within_window;
    let cap = if uncapped {
        None
    } else {
        Some(u64::from(config.speed_cap_mbs) * 1024 * 1024)
    };
    Ok(ScheduleDecision {
        within_window,
        speed_limit_bytes_per_second: cap,
        should_auto_start: within_window && config.auto_start_primary,
        should_retry_failed: within_window && config.auto_retry_failed,
    })
}

fn parse_time(value: &str) -> Result<NaiveTime, SchedulerError> {
    NaiveTime::parse_from_str(value, "%H:%M")
        .map_err(|_| SchedulerError::InvalidTime(value.to_owned()))
}

fn crosses_midnight(start: NaiveTime, stop: NaiveTime) -> bool {
    start > stop || (start.hour() == stop.hour() && start.minute() == stop.minute())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::scheduler::CompletionAction;

    fn config() -> SchedulerConfig {
        SchedulerConfig {
            enabled: true,
            start_time: "22:00".into(),
            stop_time: "06:00".into(),
            speed_cap_mbs: 15,
            nightly_uncapped: true,
            auto_start_primary: true,
            auto_retry_failed: true,
            completion_action: CompletionAction::NotifyOnly,
        }
    }

    #[test]
    fn handles_overnight_window_and_uncapped_period() {
        let config = config();
        let active = evaluate(&config, NaiveTime::from_hms_opt(23, 0, 0).unwrap()).unwrap();
        assert!(active.within_window);
        assert_eq!(active.speed_limit_bytes_per_second, Some(15 * 1024 * 1024));
        let daytime = evaluate(&config, NaiveTime::from_hms_opt(12, 0, 0).unwrap()).unwrap();
        assert!(!daytime.within_window);
        assert_eq!(daytime.speed_limit_bytes_per_second, None);
    }

    #[test]
    fn rejects_malformed_times() {
        let mut config = config();
        config.start_time = "25:90".into();
        assert!(matches!(
            evaluate(&config, NaiveTime::MIN),
            Err(SchedulerError::InvalidTime(_))
        ));
    }
}
