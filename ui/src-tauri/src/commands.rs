use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use ty_analytics::{CategoryTime, DayReport, Hit, RangeHours, SiteList, TimeRange};
use ty_settings::{FocusSession, Settings, Todo};

use crate::client::TallyHttpClient;
use crate::dates::{parse_day_range, parse_range};
use crate::export::write_export_file;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerStatus {
    pub reachable: bool,
}

#[tauri::command]
pub async fn get_day(date: String) -> Result<DayReport, String> {
    let settings = ty_settings::load().unwrap_or_default();
    let range = parse_day_range(&date, &settings.day_start)?;
    let client = TallyHttpClient::from_port(settings.port);
    let events = client
        .fetch_all_events(Some(range.start), Some(range.end))
        .await?;

    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ty_analytics::build_day_report(
            &events.window,
            &events.afk,
            &events.web,
            range,
            &settings.day_start,
        )
    })) {
        Ok(report) => Ok(report),
        Err(_) => Err("ty_analytics::build_day_report is not yet implemented".to_string()),
    }
}

#[tauri::command]
pub async fn get_range_hours(from: String, to: String) -> Result<RangeHours, String> {
    let settings = ty_settings::load().unwrap_or_default();
    let range = parse_range(&from, &to, &settings.day_start)?;
    let client = TallyHttpClient::from_port(settings.port);
    let events = client
        .fetch_all_events(Some(range.start), Some(range.end))
        .await?;

    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ty_analytics::build_range_hours(
            &events.window,
            &events.afk,
            range,
            &settings.day_start,
        )
    })) {
        Ok(hours) => Ok(hours),
        Err(_) => Err("ty_analytics::build_range_hours is not yet implemented".to_string()),
    }
}

#[tauri::command]
pub async fn get_category_times(from: String, to: String) -> Result<Vec<CategoryTime>, String> {
    let settings = ty_settings::load().map_err(|e| format!("Failed to load settings: {}", e))?;
    let range = parse_range(&from, &to, &settings.day_start)?;
    let events = TallyHttpClient::from_port(settings.port)
        .fetch_all_events(Some(range.start), Some(range.end))
        .await?;
    let segments =
        ty_analytics::build_segments(&events.window, &events.afk, &events.web, &range);
    Ok(ty_analytics::category_times(&segments, &settings.categories))
}

#[tauri::command]
pub async fn get_sites(from: String, to: String) -> Result<SiteList, String> {
    let settings = ty_settings::load().unwrap_or_default();
    let range = parse_range(&from, &to, &settings.day_start)?;
    let client = TallyHttpClient::from_port(settings.port);
    let events = client
        .fetch_all_events(Some(range.start), Some(range.end))
        .await?;

    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ty_analytics::build_site_list(
            &events.window,
            &events.afk,
            &events.web,
            range,
        )
    })) {
        Ok(sites) => Ok(sites),
        Err(_) => Err("ty_analytics::build_site_list is not yet implemented".to_string()),
    }
}

#[tauri::command]
pub async fn search(
    query: String,
    mode: String,
    site: Option<String>,
    from: Option<String>,
    to: Option<String>,
) -> Result<Vec<Hit>, String> {
    let settings = ty_settings::load().unwrap_or_default();
    let range = match (from.as_deref(), to.as_deref()) {
        (Some(f), Some(t)) => parse_range(f, t, &settings.day_start)?,
        (Some(f), None) => parse_range(f, &Utc::now().to_rfc3339(), &settings.day_start)?,
        (None, Some(t)) => parse_range("1970-01-01T00:00:00Z", t, &settings.day_start)?,
        (None, None) => TimeRange {
            start: DateTime::<Utc>::UNIX_EPOCH,
            end: Utc::now() + Duration::days(1),
        },
    };

    let client = TallyHttpClient::from_port(settings.port);
    let events = client
        .fetch_all_events(Some(range.start), Some(range.end))
        .await?;

    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let site_list = ty_analytics::build_site_list(
            &events.window,
            &events.afk,
            &events.web,
            range,
        );
        let index = ty_analytics::build_search_index(&site_list);
        ty_analytics::search(&index, &query, &mode, site.as_deref())
    })) {
        Ok(hits) => Ok(hits),
        Err(_) => Err("ty_analytics::search is not yet implemented".to_string()),
    }
}

#[tauri::command]
pub async fn export_json(from: String, to: String, path: String) -> Result<String, String> {
    let settings = ty_settings::load().unwrap_or_default();
    let range = parse_range(&from, &to, &settings.day_start)?;
    let client = TallyHttpClient::from_port(settings.port);
    let events = client
        .fetch_all_events(Some(range.start), Some(range.end))
        .await?;

    write_export_file(&path, range, events, &settings)
}

#[tauri::command]
pub fn get_settings() -> Result<Settings, String> {
    ty_settings::load().map_err(|e| format!("Failed to load settings: {}", e))
}

#[tauri::command]
pub fn set_settings(settings: Settings) -> Result<Settings, String> {
    ty_settings::save(&settings)
        .map(|_| settings)
        .map_err(|e| format!("Failed to save settings: {}", e))
}

#[tauri::command]
pub fn get_todos() -> Result<Vec<Todo>, String> {
    ty_settings::load_todos().map_err(|e| format!("Failed to load the to-do list: {}", e))
}

#[tauri::command]
pub fn save_todos(todos: Vec<Todo>) -> Result<Vec<Todo>, String> {
    ty_settings::save_todos(&todos)
        .map(|_| todos)
        .map_err(|e| format!("Failed to save the to-do list: {}", e))
}

#[tauri::command]
pub fn get_focus() -> Result<Option<FocusSession>, String> {
    ty_settings::load_focus()
        .map(|session| session.filter(|s| s.ends_at > Utc::now()))
        .map_err(|e| format!("Failed to load the focus session: {}", e))
}

#[tauri::command]
pub fn start_focus(
    minutes: u32,
    task_id: Option<String>,
    task_title: Option<String>,
) -> Result<FocusSession, String> {
    ty_settings::start_focus(minutes, task_id, task_title).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn stop_focus() -> Result<(), String> {
    ty_settings::save_focus(None).map_err(|e| format!("Failed to stop the focus session: {}", e))
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct FocusStats {
    /// Active seconds in focus sessions today.
    pub today_secs: f64,
    /// Active seconds in focus sessions ever, per task id.
    pub by_task: HashMap<String, f64>,
}

#[tauri::command]
pub async fn get_focus_stats() -> Result<FocusStats, String> {
    let settings = ty_settings::load().unwrap_or_default();
    let day_start = ty_analytics::parse_day_start(&settings.day_start);
    let today = ty_analytics::date_for_time(Utc::now(), day_start).to_string();
    let today = parse_day_range(&today, &settings.day_start)?;
    let events = TallyHttpClient::from_port(settings.port).fetch_focus_events().await?;
    let mut stats = FocusStats::default();
    for event in &events {
        let overlap = event.end_time().min(today.end) - event.timestamp.max(today.start);
        stats.today_secs += overlap.num_milliseconds().max(0) as f64 / 1000.0;
        if let Some(id) = event.data["task_id"].as_str() {
            *stats.by_task.entry(id.to_string()).or_default() += event.duration;
        }
    }
    Ok(stats)
}

#[tauri::command]
pub async fn server_status() -> Result<ServerStatus, String> {
    let port = ty_settings::load().map(|s| s.port).unwrap_or(ty_settings::DEFAULT_PORT);
    let client = TallyHttpClient::from_port(port);
    let reachable = client.check_server_status().await;
    Ok(ServerStatus { reachable })
}
