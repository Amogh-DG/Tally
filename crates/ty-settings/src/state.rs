//! Files next to settings.json that the UI and the watcher share.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{read_json, settings_path, write_json, Error};

fn state_path(name: &str) -> PathBuf {
    settings_path().with_file_name(name)
}

/// A task in the to-do list. Only the UI writes the list; the watcher reads it for reminders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub id: String,
    pub title: String,
    pub due: Option<DateTime<Utc>>,
    pub done_at: Option<DateTime<Utc>>,
    pub created: DateTime<Utc>,
}

pub fn load_todos() -> Result<Vec<Todo>, Error> {
    read_json(state_path("todos.json"))
}

pub fn save_todos(todos: &[Todo]) -> Result<(), Error> {
    write_json(state_path("todos.json"), &todos)
}

/// A running focus session. Started and stopped by the UI or the tray, ended by the watcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusSession {
    pub started_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub task_id: Option<String>,
    pub task_title: Option<String>,
}

/// The stored session, even if its end has passed (the watcher still has to report it).
pub fn load_focus() -> Result<Option<FocusSession>, Error> {
    read_json(state_path("focus.json"))
}

/// Replaces the running session. `None` stops it.
pub fn save_focus(session: Option<&FocusSession>) -> Result<(), Error> {
    write_json(state_path("focus.json"), &session)
}

pub fn start_focus(
    minutes: u32,
    task_id: Option<String>,
    task_title: Option<String>,
) -> Result<FocusSession, Error> {
    if !(1..=480).contains(&minutes) {
        return Err("A focus session lasts between 1 and 480 minutes".into());
    }
    let started_at = Utc::now();
    let session = FocusSession {
        started_at,
        ends_at: started_at + chrono::Duration::minutes(minutes.into()),
        task_id,
        task_title,
    };
    save_focus(Some(&session))?;
    Ok(session)
}
