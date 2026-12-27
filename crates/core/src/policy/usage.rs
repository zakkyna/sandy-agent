//! A request costs a step even if its answer never arrives. Only a new UTC day
//! can replenish the daily allowance, not a late count or a restart.
use crate::agent::Trouble;
use crate::ports::UnixMillis;
use crate::protocol_chat::FreeSteps;
use serde::{Deserialize, Serialize};

const DAY: u64 = 86_400_000;
const MINUTE: u64 = 60_000;
const RESET_WINDOW: u64 = 10 * MINUTE;

/// A service may name a reset time or give none. In the latter case Sandy
/// must wait for the person to connect again, not guess when to retry.
pub fn active(limit: Option<Trouble>, now: u64) -> Option<Trouble> {
    limit.filter(|limit| match limit {
        Trouble::Limit { until } | Trouble::MinuteLimit { until } => {
            until.is_none_or(|at| at.0 > now)
        }
        _ => false,
    })
}

/// A late reply cannot shorten a pause. Without a reset time there is
/// nothing to schedule until the person reconnects.
pub fn longer(previous: Option<Trouble>, next: Trouble) -> Trouble {
    match next {
        Trouble::Limit { until: Some(at) } | Trouble::MinuteLimit { until: Some(at) } => {
            active(previous, at.0).unwrap_or(next)
        }
        _ => next,
    }
}

/// Keep a limit only when the report itself confirms it.
fn confirmed(report: FreeSteps) -> FreeSteps {
    let limit = report
        .limit
        .filter(|limit| *limit > 0 && report.used.checked_add(report.left) == Some(*limit));
    FreeSteps { limit, ..report }
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Quota {
    day: u64,
    provider: Option<FreeSteps>,
    /// The very first report after midnight may still be yesterday's count.
    /// Older files are conservative: they may already include reservations.
    #[serde(default)]
    checking_reset: bool,
    recent: Vec<u64>,
    limit: Option<Trouble>,
}

impl Quota {
    /// Count shared use reported by the service, but never refund an attempt
    /// on the strength of a delayed report.
    pub fn observe(&mut self, now: u64, report: FreeSteps) {
        let report = confirmed(report);
        let day = now / DAY;
        if day > self.day {
            self.day = day;
            self.provider = None;
        }
        if day == self.day {
            self.provider = Some(match self.provider {
                None => {
                    self.checking_reset =
                        now % DAY < RESET_WINDOW && report.left == 0 && report.used > 0;
                    // A possibly stale first report never supplies a denominator.
                    FreeSteps {
                        limit: if self.checking_reset {
                            None
                        } else {
                            report.limit
                        },
                        ..report
                    }
                }
                // No step could have been reserved against the initial zero.
                // Only falling usage confirms a reset. Keep the lower cap.
                Some(last) if self.checking_reset && report.used < last.used => {
                    self.checking_reset = false;
                    FreeSteps {
                        used: report.used,
                        left: report.left.min(last.used - report.used),
                        limit: None,
                    }
                }
                // A higher count cannot raise the cap implied by the first zero.
                Some(last) if self.checking_reset => last,
                Some(last) => {
                    let used = last.used.max(report.used);
                    let left = last.left.min(report.left);
                    // Both reports must agree on the total, and the merged
                    // count must still add up to it.
                    let limit = last.limit.filter(|total| {
                        report.limit == Some(*total) && used.checked_add(left) == Some(*total)
                    });
                    FreeSteps { used, left, limit }
                }
            });
        }
    }

    /// Crossing a day boundary hides the old count. Only a fresh report can
    /// establish today's allowance, even if the app never closed.
    pub fn available(&self, now: u64) -> Option<FreeSteps> {
        self.provider.filter(|_| now / DAY == self.day)
    }

    pub fn pause(&mut self, limit: Trouble) {
        self.limit = Some(longer(self.limit, limit));
    }

    /// A report requested yesterday cannot authorize today's first request.
    pub fn reserve_checked(
        &mut self,
        started: u64,
        now: u64,
        report: FreeSteps,
    ) -> Result<(), Trouble> {
        if started / DAY != now / DAY {
            return Err(Trouble::Limit {
                until: Some(UnixMillis(now.saturating_add(MINUTE))),
            });
        }
        self.observe(now, report);
        self.reserve(now)
    }

    /// The host must save the reservation before it can send the request.
    pub fn reserve(&mut self, now: u64) -> Result<(), Trouble> {
        if let Some(limit) = active(self.limit, now) {
            return Err(limit);
        }
        let count = self.provider.as_mut().ok_or(Trouble::Offline)?;
        if self.checking_reset && now / DAY == self.day && now % DAY < RESET_WINDOW {
            // Check after a minute, then once at the end of the window. A zero
            // never authorizes sending an inference request.
            let offset = if now % DAY < MINUTE {
                MINUTE
            } else {
                RESET_WINDOW
            };
            return Err(Trouble::Limit {
                until: Some(UnixMillis((self.day * DAY).saturating_add(offset))),
            });
        }
        if now / DAY != self.day || count.left == 0 {
            if now / DAY == self.day {
                self.checking_reset = false;
            }
            return Err(Trouble::Limit {
                until: Some(UnixMillis(self.day.saturating_add(1).saturating_mul(DAY))),
            });
        }
        self.recent.retain(|at| at.saturating_add(MINUTE) > now);
        // The same minute covers every free model and spans midnight.
        // https://openrouter.ai/docs/api_reference/limits
        if self.recent.len() >= 20 {
            return Err(Trouble::MinuteLimit {
                until: Some(UnixMillis(self.recent[0].saturating_add(MINUTE))),
            });
        }
        self.recent.push(now);
        count.left -= 1;
        count.used = count.used.saturating_add(1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(used: u64, left: u64, limit: Option<u64>) -> FreeSteps {
        FreeSteps { used, left, limit }
    }

    // Fault, U08: the service still shows yesterday's zero at UTC midnight.
    #[test]
    fn the_first_empty_count_of_the_day_is_checked_again() {
        let mut quota = Quota::default();
        let empty = steps(50, 0, None);
        quota.observe(DAY, empty);
        quota.observe(2 * DAY, empty);
        let pause = quota.reserve(2 * DAY).unwrap_err();
        quota.pause(pause);
        let saved = serde_json::to_vec(&quota).unwrap();
        let mut quota: Quota = serde_json::from_slice(&saved).unwrap();
        let later = 2 * DAY + MINUTE;
        quota.observe(later, steps(0, 50, None));
        assert_eq!(quota.reserve(later), Ok(()));
        assert_eq!(quota.available(later), Some(steps(1, 49, None)));
    }

    // Fault, U08: an old count arrives after midnight. Later reports must not
    // increase the first cap or replenish a step we already reserved.
    #[test]
    fn checking_the_reset_cannot_raise_the_cap_or_refund_a_step() {
        let mut quota = Quota::default();
        let plenty = steps(0, 50, None);
        assert!(quota.reserve_checked(DAY - 1, DAY, plenty).is_err());
        assert_eq!(quota.available(DAY), None);
        quota.observe(DAY, steps(1, 0, None));
        quota.observe(DAY, steps(50, 0, None));
        assert_eq!(quota.reserve_checked(DAY, DAY, plenty), Ok(()));
        let now = DAY + MINUTE;
        assert_eq!(
            quota.reserve_checked(now, now, plenty),
            Err(Trouble::Limit {
                until: Some(UnixMillis(2 * DAY)),
            })
        );
        assert_eq!(quota.available(now), Some(steps(1, 0, None)));
    }

    // Fault, U08: a real zero remains a refusal. Recheck only at the two
    // boundaries, then wait until tomorrow even if an older reply arrives.
    #[test]
    fn an_empty_allowance_never_grants_a_request() {
        let mut quota = Quota::default();
        let empty = steps(50, 0, None);
        for (now, next) in [
            (DAY, DAY + MINUTE),
            (DAY + MINUTE, DAY + RESET_WINDOW),
            (DAY + RESET_WINDOW, 2 * DAY),
        ] {
            let err = quota.reserve_checked(now, now, empty).unwrap_err();
            assert_eq!(
                err,
                Trouble::Limit {
                    until: Some(UnixMillis(next))
                }
            );
            quota.pause(err);
        }
        quota.observe(DAY + RESET_WINDOW + 1, steps(0, 50, None));
        assert_eq!(quota.available(DAY + RESET_WINDOW + 1), Some(empty));
    }

    // Fault, U04: a delayed answer, restart and the clock moving backwards.
    #[test]
    fn only_a_new_day_replenishes_the_allowance() {
        let mut quota = Quota::default();
        let report = steps(49, 1, None);
        quota.observe(DAY, report);
        assert_eq!(quota.reserve(DAY), Ok(()));
        let saved = serde_json::to_vec(&quota).unwrap();
        let mut quota: Quota = serde_json::from_slice(&saved).unwrap();
        for now in [DAY + 1, DAY - 1, DAY + 2] {
            quota.observe(now, report);
            assert_eq!(quota.available(DAY).unwrap().left, 0);
            assert_eq!(quota.available(now).is_some(), now >= DAY);
            assert_eq!(
                quota.reserve(now),
                Err(Trouble::Limit {
                    until: Some(UnixMillis(2 * DAY))
                })
            );
        }
        quota.observe(2 * DAY, report);
        assert_eq!(quota.reserve(2 * DAY), Ok(()));
    }

    // Owner, U08: retries consume the same rolling minute, even at midnight.
    #[test]
    fn twenty_calls_in_a_minute_across_days() {
        let mut quota = Quota::default();
        let report = steps(0, 50, None);
        for now in (DAY - 10)..(DAY + 10) {
            quota.observe(now, report);
            assert_eq!(quota.reserve(now), Ok(()));
        }
        let next = DAY - 10 + MINUTE;
        assert_eq!(
            quota.reserve(next - 1),
            Err(Trouble::MinuteLimit {
                until: Some(UnixMillis(next))
            })
        );
        assert_eq!(quota.reserve(next), Ok(()));
    }

    // Fault, U08: an earlier request can report a shorter reset time later.
    #[test]
    fn a_late_minute_limit_cannot_shorten_a_longer_pause() {
        let mut quota = Quota::default();
        quota.observe(1, steps(1, 49, None));
        let day = Trouble::Limit {
            until: Some(UnixMillis(DAY)),
        };
        quota.pause(day);
        quota.pause(Trouble::MinuteLimit {
            until: Some(UnixMillis(MINUTE)),
        });
        assert_eq!(quota.reserve(MINUTE + 1), Err(day));
    }

    // Owner, T18: a confirmed total survives valid reservations and stale reports.
    #[test]
    fn a_confirmed_limit_survives_reservations_and_stale_reports() {
        let mut quota = Quota::default();
        let report = steps(10, 40, Some(50));
        quota.observe(DAY, report);
        assert_eq!(quota.reserve(DAY), Ok(()));
        quota.observe(DAY + 1, report);
        assert_eq!(quota.available(DAY + 1), Some(steps(11, 39, Some(50))));
    }

    // Owner, T18: stale, changed or inconsistent counts never create a denominator.
    #[test]
    fn a_stale_or_changed_report_never_creates_a_denominator() {
        let mut quota = Quota::default();
        quota.observe(DAY, steps(10, 40, None));
        quota.observe(DAY + 1, steps(10, 40, Some(50)));
        assert_eq!(quota.available(DAY + 1).unwrap().limit, None);

        let mut quota = Quota::default();
        quota.observe(DAY, steps(10, 40, Some(50)));
        quota.observe(DAY + 1, steps(10, 90, Some(100)));
        let seen = quota.available(DAY + 1).unwrap();
        assert_eq!((seen.used, seen.left, seen.limit), (10, 40, None));
        quota.observe(DAY + 2, steps(10, 40, Some(50)));
        assert_eq!(quota.available(DAY + 2).unwrap().limit, None);

        for (used, left, limit) in [(10, 30, 50), (0, 0, 0), (u64::MAX, 1, u64::MAX)] {
            let mut quota = Quota::default();
            quota.observe(DAY, steps(used, left, Some(limit)));
            let seen = quota.available(DAY).unwrap();
            assert_eq!((seen.used, seen.left, seen.limit), (used, left, None));
        }
    }

    // Owner, T18: a suspicious midnight zero gives no percent after the reset.
    #[test]
    fn a_suspicious_reset_discards_the_limit() {
        let mut quota = Quota::default();
        quota.observe(DAY, steps(50, 0, Some(50)));
        assert_eq!(quota.available(DAY).unwrap().limit, None);
        let later = DAY + MINUTE;
        quota.observe(later, steps(0, 50, Some(50)));
        assert_eq!(quota.available(later), Some(steps(0, 50, None)));
    }

    // Owner, T18: older hosts and saved files omit the limit.
    #[test]
    fn legacy_json_has_no_limit() {
        let old: FreeSteps = serde_json::from_str(r#"{"used":3,"left":7}"#).unwrap();
        assert_eq!(old, steps(3, 7, None));
        assert_eq!(
            serde_json::to_string(&old).unwrap(),
            r#"{"used":3,"left":7}"#
        );
        let saved = r#"{"day":1,"provider":{"used":3,"left":7},"recent":[],"limit":null}"#;
        let quota: Quota = serde_json::from_str(saved).unwrap();
        assert_eq!(quota.available(DAY), Some(old));
        let with: FreeSteps = serde_json::from_str(r#"{"used":3,"left":7,"limit":10}"#).unwrap();
        assert_eq!(with.limit, Some(10));
    }

    // A legacy record has no explicit total, so a valid 777 pair is never adopted.
    #[test]
    fn a_valid_pair_never_infers_a_total_for_a_legacy_record() {
        let saved = r#"{"day":1,"provider":{"used":700,"left":77},"recent":[],"limit":null}"#;
        let mut quota: Quota = serde_json::from_str(saved).unwrap();
        quota.observe(DAY + 1, steps(700, 77, Some(777)));
        assert_eq!(quota.available(DAY + 1), Some(steps(700, 77, None)));
        assert_eq!(quota.reserve(DAY + RESET_WINDOW + 1), Ok(()));
        quota.observe(DAY + RESET_WINDOW + 2, steps(701, 76, Some(777)));
        assert_eq!(quota.available(DAY + RESET_WINDOW + 2).unwrap().limit, None);
    }

    // An explicit zero away from midnight is real, so its total stays confirmed.
    #[test]
    fn an_explicit_zero_away_from_midnight_keeps_its_confirmed_limit() {
        let mut quota = Quota::default();
        let now = DAY + RESET_WINDOW + 1;
        quota.observe(now, steps(50, 0, Some(50)));
        assert_eq!(quota.available(now), Some(steps(50, 0, Some(50))));
        assert_eq!(
            quota.reserve(now),
            Err(Trouble::Limit {
                until: Some(UnixMillis(2 * DAY)),
            })
        );
    }
}
