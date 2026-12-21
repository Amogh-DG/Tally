use std::collections::HashMap;

use chrono::NaiveTime;
use ty_analytics::{category_times, Segment};
use ty_settings::{Category, GoalKind};

use crate::focus::{app_label, minutes_text};

/// Today's progress on one category's goal.
#[derive(Debug, Clone, PartialEq)]
pub struct Goal {
    pub name: String,
    pub secs: f64,
    pub goal_mins: u32,
    pub kind: GoalKind,
}

pub fn goals_today(segments: &[Segment], categories: &[Category]) -> Vec<Goal> {
    category_times(segments, categories)
        .into_iter()
        .zip(categories)
        .filter_map(|(time, category)| {
            let goal_mins = category.goal_mins?;
            // "At least 0 minutes" is not a goal.
            (goal_mins > 0 || category.goal_kind == GoalKind::AtMost).then(|| Goal {
                name: time.name,
                secs: time.secs,
                goal_mins,
                kind: category.goal_kind,
            })
        })
        .collect()
}

impl Goal {
    /// The moment worth a notification: target reached, or limit passed.
    pub fn crossed(&self) -> bool {
        let goal_secs = f64::from(self.goal_mins) * 60.0;
        match self.kind {
            GoalKind::AtLeast => self.secs >= goal_secs,
            GoalKind::AtMost => self.secs >= goal_secs + 60.0,
        }
    }

    pub fn notice(&self) -> (String, String) {
        let goal = minutes_text(self.goal_mins.into());
        match self.kind {
            GoalKind::AtLeast => (
                format!("{}: goal reached", self.name),
                format!("You did your {goal} for today."),
            ),
            GoalKind::AtMost => (
                format!("{}: over your limit", self.name),
                format!("You wanted to stay under {goal} today."),
            ),
        }
    }

    fn time(&self) -> String {
        minutes_text((self.secs / 60.0) as i64)
    }

    fn progress(&self) -> String {
        let goal = minutes_text(self.goal_mins.into());
        match self.kind {
            GoalKind::AtLeast => format!("{} {} of {goal}", self.name, self.time()),
            GoalKind::AtMost => format!("{} {} (max {goal})", self.name, self.time()),
        }
    }

    fn result(&self) -> String {
        let goal = minutes_text(self.goal_mins.into());
        let result = match (self.kind, self.crossed()) {
            (GoalKind::AtLeast, true) => "goal met".to_string(),
            (GoalKind::AtLeast, false) => format!("goal was {goal}"),
            (GoalKind::AtMost, false) => "within limit".to_string(),
            (GoalKind::AtMost, true) => format!("limit was {goal}"),
        };
        format!("{} {} ({result})", self.name, self.time())
    }
}

/// One line for the tray menu.
pub fn progress_line(goals: &[Goal]) -> Option<String> {
    let parts: Vec<_> = goals.iter().map(Goal::progress).collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// True once the clock passed the "HH:MM" recap time. Empty or invalid means off.
pub fn recap_due(now: NaiveTime, recap_time: &str) -> bool {
    NaiveTime::parse_from_str(recap_time.trim(), "%H:%M").is_ok_and(|t| now >= t)
}

pub fn recap_text(segments: &[Segment], goals: &[Goal]) -> (String, String) {
    let total: f64 = segments.iter().map(Segment::secs).sum();
    let mut apps: HashMap<&str, f64> = HashMap::new();
    for s in segments {
        *apps.entry(&s.app).or_default() += s.secs();
    }
    let mut apps: Vec<_> = apps.into_iter().filter(|(_, secs)| *secs >= 60.0).collect();
    apps.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));

    let time = |secs: f64| minutes_text((secs / 60.0) as i64);
    let mut lines = Vec::new();
    if !apps.is_empty() {
        let top: Vec<_> = apps
            .iter()
            .take(3)
            .map(|(app, secs)| format!("{} {}", app_label(app), time(*secs)))
            .collect();
        lines.push(format!("Most time: {}", top.join(", ")));
    }
    if !goals.is_empty() {
        lines.push(goals.iter().map(Goal::result).collect::<Vec<_>>().join(", "));
    }
    (format!("Your day: {} active", time(total)), lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;

    fn segment(app: &str, mins: i64) -> Segment {
        let start = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        Segment {
            start,
            end: start + chrono::Duration::minutes(mins),
            app: app.into(),
            title: String::new(),
            url: String::new(),
        }
    }

    fn category(name: &str, pattern: &str, goal_mins: Option<u32>, goal_kind: GoalKind) -> Category {
        Category { name: name.into(), patterns: vec![pattern.into()], goal_mins, goal_kind }
    }

    #[test]
    fn goals_and_recap() {
        let segments = [segment("code.exe", 245), segment("Discord.exe", 80), segment("a.exe", 5)];
        let goals = goals_today(
            &segments,
            &[
                category("Work", "code", Some(240), GoalKind::AtLeast),
                category("Social", "discord", Some(60), GoalKind::AtMost),
                category("Games", "steam", None, GoalKind::AtMost),
                category("Reading", "books", Some(30), GoalKind::AtLeast),
                category("Zero", "zero", Some(0), GoalKind::AtLeast),
            ],
        );
        assert_eq!(
            progress_line(&goals).unwrap(),
            "Work 4h 5m of 4h, Social 1h 20m (max 1h), Reading 0m of 30m"
        );
        let crossed: Vec<_> = goals.iter().filter(|g| g.crossed()).map(|g| g.notice().0).collect();
        assert_eq!(crossed, ["Work: goal reached", "Social: over your limit"]);

        let (title, body) = recap_text(&segments, &goals);
        assert_eq!(title, "Your day: 5h 30m active");
        assert_eq!(
            body,
            "Most time: code 4h 5m, Discord 1h 20m, a 5m\n\
             Work 4h 5m (goal met), Social 1h 20m (limit was 1h), Reading 0m (goal was 30m)"
        );
        assert_eq!(progress_line(&[]), None);
    }

    #[test]
    fn recap_time() {
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        assert!(!recap_due(at(20, 59), "21:00"));
        assert!(recap_due(at(21, 0), "21:00"));
        assert!(!recap_due(at(23, 0), ""));
        assert!(!recap_due(at(23, 0), "nope"));
    }
}
