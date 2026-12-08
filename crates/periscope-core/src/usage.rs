//! The plan usage Claude Code reports in its stream (`rate_limit_event`): how
//! much of the 5-hour and the 7-day window is used, and when each resets.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct QuotaWindow {
    /// 0.0 to 1.0.
    pub utilization: f64,
    /// Unix seconds.
    pub resets_at: u64,
}

impl QuotaWindow {
    /// The share used, in percent, as of `now` (Unix seconds); a window that
    /// has reset since it was reported counts as unused.
    pub fn percent(&self, now: u64) -> f64 {
        if now >= self.resets_at {
            0.0
        } else {
            self.utilization * 100.0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Quota {
    pub five_hour: Option<QuotaWindow>,
    pub seven_day: Option<QuotaWindow>,
}

/// Which limit stopped automatic reviews.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tripped {
    FiveHour { percent: f64, limit: u8 },
    SevenDay { percent: f64, limit: u8 },
}

impl Quota {
    /// The first window at or over its limit. A limit of `None` is off.
    pub fn tripped(
        &self,
        five_hour: Option<u8>,
        seven_day: Option<u8>,
        now: u64,
    ) -> Option<Tripped> {
        let over = |w: Option<QuotaWindow>, limit: Option<u8>| {
            let (w, limit) = (w?, limit?);
            let percent = w.percent(now);
            (percent >= f64::from(limit)).then_some((percent, limit))
        };
        over(self.five_hour, five_hour)
            .map(|(percent, limit)| Tripped::FiveHour { percent, limit })
            .or_else(|| {
                over(self.seven_day, seven_day)
                    .map(|(percent, limit)| Tripped::SevenDay { percent, limit })
            })
    }
}

/// The usage in the last `rate_limit_event` of a session log
/// (`<elapsed ms>\t<event>` lines); `None` when the log has none, as with an
/// API key instead of a plan.
pub fn latest_quota(log: &str) -> Option<Quota> {
    log.lines().rev().find_map(|line| {
        let event: Value = serde_json::from_str(line.split_once('\t')?.1).ok()?;
        if event["type"] != "rate_limit_event" {
            return None;
        }
        let windows = &event["rate_limit_info"]["unifiedWindows"];
        let window = |name: &str| {
            let w = &windows[name];
            Some(QuotaWindow {
                utilization: w["utilization"].as_f64()?,
                resets_at: w["resetsAt"].as_u64()?,
            })
        };
        let quota = Quota {
            five_hour: window("five_hour"),
            seven_day: window("seven_day"),
        };
        (quota != Quota::default()).then_some(quota)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENT: &str = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1000,"rateLimitType":"five_hour","unifiedWindows":{"five_hour":{"utilization":0.38,"resetsAt":1000,"status":"allowed"},"seven_day":{"utilization":0.82,"resetsAt":5000,"status":"allowed"}}}}"#;

    #[test]
    fn the_last_event_wins_and_other_lines_are_skipped() {
        let older = EVENT.replace("0.38", "0.10");
        let log = format!("1\t{older}\n2\t{EVENT}\n3\t{{\"type\":\"result\"}}\nnot an event\n");
        let q = latest_quota(&log).unwrap();
        assert_eq!(q.five_hour.unwrap().utilization, 0.38);
        assert_eq!(q.seven_day.unwrap().resets_at, 5000);
        assert_eq!(latest_quota("1\t{\"type\":\"result\"}"), None);
    }

    #[test]
    fn limits_trip_until_the_window_resets() {
        let q = latest_quota(&format!("1\t{EVENT}")).unwrap();
        assert_eq!(q.tripped(Some(50), None, 0), None);
        assert_eq!(
            q.tripped(Some(30), Some(80), 0),
            Some(Tripped::FiveHour {
                percent: 38.0,
                limit: 30
            })
        );
        assert!(matches!(
            q.tripped(Some(50), Some(80), 0),
            Some(Tripped::SevenDay { limit: 80, .. })
        ));
        assert_eq!(
            q.tripped(Some(30), None, 1000),
            None,
            "the 5-hour window reset"
        );
        assert_eq!(q.tripped(None, None, 0), None);
    }
}
