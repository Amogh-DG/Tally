use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a blocked window may stay in front after the warning.
pub const GRACE: Duration = Duration::from_secs(10);
/// Warn at most this often per rule, so reopening a window does not spam notifications.
const WARN_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq, Eq)]
pub enum BlockAction {
    Nothing,
    Warn,
    Minimize,
}

/// Decides when a blocked window is warned about and when it is minimized.
#[derive(Default)]
pub struct Blocker {
    /// Rule matched by the window in front, and since when.
    current: Option<(String, Instant)>,
    warned: HashMap<String, Instant>,
}

impl Blocker {
    /// Call once per poll with the rule the foreground window breaks, if any.
    pub fn check(&mut self, now: Instant, rule: Option<&str>) -> BlockAction {
        let Some(rule) = rule else {
            self.current = None;
            return BlockAction::Nothing;
        };
        match &mut self.current {
            Some((name, since)) if name == rule => {
                if now.duration_since(*since) < GRACE {
                    return BlockAction::Nothing;
                }
                // Restart the clock: if minimizing fails, try again later, not every second.
                *since = now;
                BlockAction::Minimize
            }
            _ => {
                self.current = Some((rule.to_string(), now));
                let quiet = self
                    .warned
                    .get(rule)
                    .is_some_and(|t| now.duration_since(*t) < WARN_EVERY);
                if quiet {
                    return BlockAction::Nothing;
                }
                self.warned.insert(rule.to_string(), now);
                BlockAction::Warn
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_then_minimizes_after_grace() {
        let mut b = Blocker::default();
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        assert_eq!(b.check(at(0), Some("youtube")), BlockAction::Warn);
        assert_eq!(b.check(at(9), Some("youtube")), BlockAction::Nothing);
        assert_eq!(b.check(at(10), Some("youtube")), BlockAction::Minimize);
        // Still in front (for example an admin window): retried after another grace period.
        assert_eq!(b.check(at(11), Some("youtube")), BlockAction::Nothing);
        assert_eq!(b.check(at(20), Some("youtube")), BlockAction::Minimize);
    }

    #[test]
    fn leaving_resets_the_grace_period_without_a_second_warning() {
        let mut b = Blocker::default();
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        assert_eq!(b.check(at(0), Some("youtube")), BlockAction::Warn);
        assert_eq!(b.check(at(5), None), BlockAction::Nothing);
        assert_eq!(b.check(at(8), Some("youtube")), BlockAction::Nothing);
        assert_eq!(b.check(at(17), Some("youtube")), BlockAction::Nothing);
        assert_eq!(b.check(at(18), Some("youtube")), BlockAction::Minimize);
        assert_eq!(b.check(at(19), Some("reddit")), BlockAction::Warn);
        assert_eq!(b.check(at(70), None), BlockAction::Nothing);
        assert_eq!(b.check(at(71), Some("youtube")), BlockAction::Warn);
    }
}
