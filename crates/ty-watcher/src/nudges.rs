//! Notifications that must go out once.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use ty_settings::Todo;

/// Remembers which notifications went out, also across restarts.
pub struct Sent {
    path: PathBuf,
    keys: BTreeMap<String, DateTime<Utc>>,
}

impl Sent {
    pub fn load(path: PathBuf) -> Self {
        let keys = ty_settings::read_json(&path).unwrap_or_default();
        Self { path, keys }
    }

    /// True the first time a key is seen.
    pub fn first_time(&mut self, key: String, now: DateTime<Utc>) -> bool {
        if self.keys.contains_key(&key) {
            return false;
        }
        self.keys.retain(|_, sent| now - *sent < chrono::Duration::days(60));
        self.keys.insert(key, now);
        if let Err(e) = ty_settings::write_json(&self.path, &self.keys) {
            eprintln!("could not save sent notifications: {e}");
        }
        true
    }
}

/// Open tasks whose time has come and that were not announced yet. Moving a task's due
/// time announces it again.
pub fn newly_due<'a>(todos: &'a [Todo], now: DateTime<Utc>, sent: &mut Sent) -> Vec<&'a Todo> {
    todos
        .iter()
        .filter(|t| t.done_at.is_none())
        .filter(|t| match t.due {
            Some(due) => due <= now && sent.first_time(format!("todo:{}:{due}", t.id), now),
            None => false,
        })
        .collect()
}

pub fn reminder_text(due: &[&Todo]) -> Option<(String, String)> {
    match due {
        [] => None,
        [one] => Some(("Task due".to_string(), one.title.clone())),
        many => {
            let titles: Vec<_> = many.iter().map(|t| t.title.as_str()).collect();
            Some((format!("{} tasks due", many.len()), titles.join("\n")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn todo(id: &str, due: Option<DateTime<Utc>>, done: bool) -> Todo {
        let created = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        Todo {
            id: id.into(),
            title: format!("Task {id}"),
            due,
            done_at: done.then_some(created),
            created,
        }
    }

    #[test]
    fn reminds_once_even_after_a_restart_and_again_when_moved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sent.json");
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let past = now - chrono::Duration::minutes(1);
        let mut todos = vec![
            todo("a", Some(past), false),
            todo("b", Some(now + chrono::Duration::hours(1)), false),
            todo("c", Some(past), true),
            todo("d", None, false),
        ];
        let ids = |todos: &[Todo], sent: &mut Sent| -> Vec<String> {
            newly_due(todos, now, sent).iter().map(|t| t.id.clone()).collect()
        };

        let mut sent = Sent::load(path.clone());
        assert_eq!(ids(&todos, &mut sent), ["a"]);
        assert!(ids(&todos, &mut sent).is_empty());
        let mut sent = Sent::load(path);
        assert!(ids(&todos, &mut sent).is_empty());

        todos[0].due = Some(now);
        assert_eq!(ids(&todos, &mut sent), ["a"]);
    }

    #[test]
    fn reminder_wording() {
        let (a, b) = (todo("a", None, false), todo("b", None, false));
        assert_eq!(reminder_text(&[]), None);
        assert_eq!(reminder_text(&[&a]).unwrap().1, "Task a");
        let (title, body) = reminder_text(&[&a, &b]).unwrap();
        assert_eq!((title.as_str(), body.as_str()), ("2 tasks due", "Task a\nTask b"));
    }
}
