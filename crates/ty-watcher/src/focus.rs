use std::collections::HashMap;

use chrono::{DateTime, Utc};
use ty_settings::{BlockRule, FocusSession};
use ty_winwatch::WindowSample;

/// What happened during the running session, for the summary at its end.
#[derive(Debug)]
pub struct FocusTracker {
    pub session: FocusSession,
    pub active_secs: f64,
    pub blocked: u32,
    app_secs: HashMap<String, f64>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FocusSummary {
    pub title: String,
    pub body: String,
}

impl FocusTracker {
    fn new(session: FocusSession) -> Self {
        Self {
            session,
            active_secs: 0.0,
            blocked: 0,
            app_secs: HashMap::new(),
        }
    }

    /// Follows the session file. Returns a summary when the running session ended.
    pub fn sync(
        running: &mut Option<Self>,
        stored: Option<FocusSession>,
        now: DateTime<Utc>,
    ) -> Option<FocusSummary> {
        let stored = stored.filter(|s| s.ends_at > now);
        if running.as_ref().map(|r| &r.session) == stored.as_ref() {
            return None;
        }
        let ended = std::mem::replace(running, stored.map(Self::new));
        ended.map(|r| r.summary(now))
    }

    /// Counts active time in the app that was in front.
    pub fn add_active(&mut self, app: Option<&str>, secs: f64) {
        self.active_secs += secs;
        if let Some(app) = app {
            *self.app_secs.entry(app.to_string()).or_default() += secs;
        }
    }

    pub fn time_left(&self, now: DateTime<Utc>) -> String {
        // Round up, so a session never shows "0m left".
        let secs = (self.session.ends_at - now).num_seconds().max(0);
        format!("{} left", minutes_text((secs + 59) / 60))
    }

    fn summary(&self, now: DateTime<Utc>) -> FocusSummary {
        let end = self.session.ends_at.min(now);
        let word = if now < self.session.ends_at { "stopped" } else { "done" };
        let title = match &self.session.task_title {
            Some(task) => format!("Focus {word}: {task}"),
            None => format!("Focus session {word}"),
        };
        let mut body = format!(
            "{} active of {}.",
            minutes_text((self.active_secs / 60.0).round() as i64),
            minutes_text((end - self.session.started_at).num_seconds().max(0) / 60),
        );
        let top = self.app_secs.iter().max_by(|a, b| a.1.total_cmp(b.1));
        if let Some((app, _)) = top {
            body.push_str(&format!(" Mostly {}.", app_label(app)));
        }
        if self.blocked > 0 {
            let s = if self.blocked == 1 { "" } else { "s" };
            body.push_str(&format!(" {} distraction{s} blocked.", self.blocked));
        }
        FocusSummary { title, body }
    }
}

/// "code.exe" -> "code"
pub fn app_label(app: &str) -> &str {
    let stem = app.len().saturating_sub(4);
    match app.get(stem..) {
        Some(ext) if ext.eq_ignore_ascii_case(".exe") => &app[..stem],
        _ => app,
    }
}

pub fn minutes_text(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// Rules in force right now: all of them during focus, otherwise those over their daily limit.
/// `used_secs` holds today's active seconds per pattern.
pub fn active_rules<'a>(
    rules: &'a [BlockRule],
    in_focus: bool,
    used_secs: &HashMap<String, f64>,
) -> Vec<&'a BlockRule> {
    rules
        .iter()
        .filter(|r| {
            let over_limit = r.daily_limit_mins.is_some_and(|limit| {
                used_secs.get(&r.pattern).copied().unwrap_or(0.0) >= f64::from(limit) * 60.0
            });
            !r.pattern.trim().is_empty() && (in_focus || over_limit)
        })
        .collect()
}

/// Matches a window without a known url. Tally itself is never blocked.
pub fn window_matches(sample: &WindowSample, pattern: &str) -> bool {
    !sample.app.eq_ignore_ascii_case("tidemark-ui.exe")
        && ty_analytics::pattern_matches(pattern, &sample.app, &sample.title, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn session(minutes: i64) -> FocusSession {
        let started_at = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        FocusSession {
            started_at,
            ends_at: started_at + Duration::minutes(minutes),
            task_id: None,
            task_title: None,
        }
    }

    #[test]
    fn session_runs_to_its_end_and_reports() {
        let s = session(45);
        let at = |mins| s.started_at + Duration::minutes(mins);
        let mut running = None;
        assert_eq!(FocusTracker::sync(&mut running, Some(s.clone()), at(0)), None);
        let r = running.as_mut().unwrap();
        r.add_active(Some("code.exe"), 1800.0);
        r.add_active(Some("firefox.exe"), 480.0);
        r.blocked = 2;
        assert_eq!(r.time_left(at(44) + Duration::seconds(30)), "1m left");
        assert_eq!(FocusTracker::sync(&mut running, Some(s.clone()), at(10)), None);
        assert!(running.is_some());

        let summary = FocusTracker::sync(&mut running, Some(s.clone()), at(45)).unwrap();
        assert_eq!(summary.title, "Focus session done");
        assert_eq!(summary.body, "38m active of 45m. Mostly code. 2 distractions blocked.");
        assert!(running.is_none());
        // The stale file must not restart or report the session again.
        assert_eq!(FocusTracker::sync(&mut running, Some(s.clone()), at(46)), None);
        assert!(running.is_none());
    }

    #[test]
    fn stopping_and_replacing_end_the_old_session() {
        let first = FocusSession { task_title: Some("Essay".into()), ..session(25) };
        let mut second = session(90);
        second.ends_at += Duration::minutes(1);
        let now = first.started_at + Duration::minutes(12);
        let mut running = None;
        FocusTracker::sync(&mut running, Some(first), now);
        let summary = FocusTracker::sync(&mut running, Some(second.clone()), now).unwrap();
        assert_eq!(summary.title, "Focus stopped: Essay");
        assert_eq!(summary.body, "0m active of 12m.");
        assert_eq!(running.as_ref().unwrap().session, second);
        assert!(FocusTracker::sync(&mut running, None, now).is_some());
        assert!(running.is_none());
    }

    #[test]
    fn rules_apply_in_focus_or_over_the_limit() {
        let rule = |pattern: &str, daily_limit_mins| BlockRule {
            pattern: pattern.into(),
            daily_limit_mins,
        };
        let rules = [rule("youtube", Some(30)), rule("reddit", None), rule("tiktok", Some(0)), rule(" ", Some(0))];
        let names = |in_focus, used: f64| {
            let used = HashMap::from([("youtube".to_string(), used)]);
            active_rules(&rules, in_focus, &used)
                .iter()
                .map(|r| r.pattern.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(false, 1799.0), ["tiktok"]);
        assert_eq!(names(false, 1800.0), ["youtube", "tiktok"]);
        assert_eq!(names(true, 0.0), ["youtube", "reddit", "tiktok"]);
    }

    #[test]
    fn labels() {
        assert_eq!(app_label("Code.EXE"), "Code");
        assert_eq!(app_label("é"), "é");
        assert_eq!(minutes_text(60), "1h");
        assert_eq!(minutes_text(125), "2h 5m");
    }
}
