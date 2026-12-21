use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::{Local, Utc};
use serde_json::json;
use ty_afk::{AfkMonitor, AfkStatus};
use ty_analytics::pattern_matches;
use ty_client::{Client, ClientConfig};
use ty_merge::pulsetime_for_poll;
use ty_settings::{BlockRule, Settings};
use ty_types::{BrowserPolicy, BucketSpec};
use ty_winwatch::{WindowSample, WindowWatcher};

use crate::active_time::{fetch_today, format_active_time};
use crate::blocker::{BlockAction, Blocker, GRACE};
use crate::focus::{active_rules, minutes_text, window_matches, FocusTracker};
use crate::goals::{goals_today, progress_line, recap_due, recap_text};
use crate::hostname::{afk_bucket_id, focus_bucket_id, window_bucket_id};
use crate::nudges::{newly_due, reminder_text, BreakTimer, Sent};
use crate::tray::TrayUpdater;

#[derive(Debug, Clone)]
pub struct WatcherConfig {
    pub base_url: String,
    pub queue_dir: PathBuf,
    pub hostname: String,
    pub settings: Settings,
    pub poll_window_interval: Duration,
    pub poll_afk_interval: Duration,
    pub settings_interval: Duration,
    pub active_time_interval: Duration,
    /// Shows a notification (title, body).
    pub notify: fn(&str, &str),
}

impl Default for WatcherConfig {
    fn default() -> Self {
        let settings = Settings::default();
        Self {
            base_url: format!("http://127.0.0.1:{}", settings.port),
            queue_dir: PathBuf::from("data/client_queue"),
            hostname: crate::hostname::get_sanitized_hostname(),
            settings,
            poll_window_interval: Duration::from_secs(1),
            poll_afk_interval: Duration::from_secs(5),
            settings_interval: Duration::from_secs(10),
            active_time_interval: Duration::from_secs(60),
            notify: ty_tray::notify,
        }
    }
}

pub struct WatcherHandle {
    running: Arc<AtomicBool>,
    worker_thread: Option<JoinHandle<()>>,
    client: Client,
}

impl WatcherHandle {
    /// Stops the watcher loop, flushes in-flight heartbeats to the server, and joins worker threads.
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        // Join first: a heartbeat sent after the flush would be lost.
        if let Some(handle) = self.worker_thread.take() {
            let _ = handle.join();
        }
        self.client.shutdown();
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Spawns the sensing loop on a background thread.
///
/// It records the window in front (every second) and whether you are at the PC (every
/// 5 seconds), re-reads settings every 10 seconds and today's totals every minute.
/// While `paused` is set nothing is recorded.
pub fn spawn_watcher_loop(
    config: WatcherConfig,
    paused: Arc<AtomicBool>,
    tray: TrayUpdater,
) -> WatcherHandle {
    let running = Arc::new(AtomicBool::new(true));

    let client = Client::start(ClientConfig {
        base_url: config.base_url.clone(),
        queue_dir: config.queue_dir.clone(),
        commit_interval_secs: 10,
    });

    let buckets = [
        (window_bucket_id(&config.hostname), "currentwindow", "aw-watcher-window"),
        (afk_bucket_id(&config.hostname), "afkstatus", "aw-watcher-afk"),
        (focus_bucket_id(&config.hostname), "tally.focus", "tally-focus"),
    ];
    for (id, bucket_type, client_name) in buckets {
        client.register_bucket(BucketSpec {
            id,
            bucket_type: bucket_type.to_string(),
            client: client_name.to_string(),
            hostname: config.hostname.clone(),
        });
    }

    let sensing = Sensing::new(config, client.clone(), paused, tray);
    let keep_running = Arc::clone(&running);
    let worker_thread = thread::Builder::new()
        .name("ty-watcher-sensing".to_string())
        .spawn(move || sensing.run(&keep_running))
        .expect("failed to spawn watcher thread");

    WatcherHandle {
        running,
        worker_thread: Some(worker_thread),
        client,
    }
}

/// Runs an action at most once per interval.
struct Every {
    interval: Duration,
    last: Option<Instant>,
}

impl Every {
    /// Due right away, then once per interval.
    fn new(interval: Duration) -> Self {
        Self { interval, last: None }
    }

    /// First due after `delay`.
    fn after(interval: Duration, delay: Duration) -> Self {
        let last = (Instant::now() + delay).checked_sub(interval);
        Self { interval, last }
    }

    fn due(&mut self, now: Instant) -> bool {
        let due = self.last.is_none_or(|last| now.duration_since(last) >= self.interval);
        if due {
            self.last = Some(now);
        }
        due
    }
}

struct Sensing {
    config: WatcherConfig,
    settings: Settings,
    client: Client,
    paused: Arc<AtomicBool>,
    tray: TrayUpdater,
    window_bucket: String,
    afk_bucket: String,
    focus_bucket: String,
    windows: WindowWatcher,
    afk: AfkMonitor,
    focus: Option<FocusTracker>,
    blocker: Blocker,
    sent: Sent,
    breaks: BreakTimer,
    /// App in front at the last poll.
    front_app: Option<String>,
    /// Today's active seconds per block rule pattern.
    used_secs: HashMap<String, f64>,
    http: ureq::Agent,
    /// Last policy the server accepted, and when.
    sent_policy: Option<(Instant, BrowserPolicy)>,
}

impl Sensing {
    fn new(
        config: WatcherConfig,
        client: Client,
        paused: Arc<AtomicBool>,
        tray: TrayUpdater,
    ) -> Self {
        Self {
            settings: config.settings.clone(),
            client,
            paused,
            tray,
            window_bucket: window_bucket_id(&config.hostname),
            afk_bucket: afk_bucket_id(&config.hostname),
            focus_bucket: focus_bucket_id(&config.hostname),
            windows: WindowWatcher::new(),
            afk: AfkMonitor::new(config.settings.afk_timeout_secs),
            config,
            focus: None,
            blocker: Blocker::default(),
            breaks: BreakTimer::default(),
            sent: Sent::load(ty_settings::settings_path().with_file_name("sent.json")),
            front_app: None,
            used_secs: HashMap::new(),
            http: ureq::AgentBuilder::new().timeout(Duration::from_secs(1)).build(),
            sent_policy: None,
        }
    }

    fn run(mut self, running: &AtomicBool) {
        let mut window_poll = Every::new(self.config.poll_window_interval);
        let mut afk_poll = Every::new(self.config.poll_afk_interval);
        let mut settings_poll = Every::new(self.config.settings_interval);
        // Give the first heartbeats a moment to reach the server.
        let mut today_poll =
            Every::after(self.config.active_time_interval, Duration::from_secs(2));

        while running.load(Ordering::SeqCst) {
            let now = Instant::now();
            if window_poll.due(now) {
                self.sync_focus();
                self.poll_window(now);
                self.send_browser_policy(now);
            }
            if afk_poll.due(now) {
                self.poll_afk();
            }
            if settings_poll.due(now) {
                self.reload_settings();
                self.remind();
            }
            if today_poll.due(now) {
                self.update_today();
            }
            // Sleep briefly to yield CPU and handle fast shutdown
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    /// Follows sessions started or stopped by the UI or the tray.
    fn sync_focus(&mut self) {
        let now = Utc::now();
        // Unreadable for a moment: keep the running session.
        let Ok(stored) = ty_settings::load_focus() else {
            return;
        };
        let expired = stored.as_ref().is_some_and(|s| s.ends_at <= now);
        if let Some(summary) = FocusTracker::sync(&mut self.focus, stored, now) {
            (self.config.notify)(&summary.title, &summary.body);
        }
        if expired {
            let _ = ty_settings::save_focus(None);
        }
        let left = self.focus.as_ref().map(|f| f.time_left(now));
        self.tray.update(|t| t.focus = left);
    }

    fn poll_window(&mut self, now: Instant) {
        let paused = self.is_paused();
        self.tray.update(|t| t.paused = paused);
        let sample = self.windows.poll();
        self.front_app = sample.as_ref().map(|s| s.app.clone());
        self.enforce_rules(now, sample.as_ref());
        let Some(sample) = sample else {
            return;
        };
        let private = self
            .settings
            .private_patterns
            .iter()
            .any(|p| pattern_matches(p, &sample.app, &sample.title, ""));
        if !paused && !private {
            let data = json!({ "app": sample.app, "title": sample.title });
            let pulsetime = pulsetime_for_poll(self.config.poll_window_interval.as_secs_f64());
            self.client.heartbeat(&self.window_bucket, data, pulsetime);
        }
    }

    fn enforce_rules(&mut self, now: Instant, sample: Option<&WindowSample>) {
        let broken: Option<BlockRule> = sample.and_then(|s| {
            active_rules(&self.settings.block_rules, self.focus.is_some(), &self.used_secs)
                .into_iter()
                .find(|r| window_matches(s, &r.pattern))
                .cloned()
        });
        let pattern = broken.as_ref().map(|r| r.pattern.as_str());
        let (action, Some(sample), Some(rule)) = (self.blocker.check(now, pattern), sample, broken)
        else {
            return;
        };
        match action {
            BlockAction::Nothing => {}
            BlockAction::Warn => {
                let why = match (&self.focus, rule.daily_limit_mins) {
                    (None, Some(0)) => "It is always blocked.".to_string(),
                    (None, Some(limit)) => {
                        format!("You used today's {}.", minutes_text(limit.into()))
                    }
                    _ => "It is blocked during focus sessions.".to_string(),
                };
                (self.config.notify)(
                    &format!("Leave {}", rule.pattern.trim()),
                    &format!("{why} Minimizing in {} seconds.", GRACE.as_secs()),
                );
            }
            BlockAction::Minimize => {
                if ty_winwatch::minimize_foreground(&sample.app) {
                    if let Some(focus) = &mut self.focus {
                        focus.blocked += 1;
                    }
                }
            }
        }
    }

    /// Tells the browser extension about changes right away, and repeats every 10 seconds
    /// so the server knows the watcher is alive.
    fn send_browser_policy(&mut self, now: Instant) {
        let rules = active_rules(&self.settings.block_rules, self.focus.is_some(), &self.used_secs);
        let policy = BrowserPolicy {
            paused: self.is_paused(),
            private: self.settings.private_patterns.clone(),
            blocked: rules.iter().map(|r| r.pattern.clone()).collect(),
        };
        let fresh = self.sent_policy.as_ref().is_some_and(|(sent, last)| {
            *last == policy && now.duration_since(*sent) < Duration::from_secs(10)
        });
        if fresh {
            return;
        }
        let url = format!("{}/api/0/tally/browser-policy", self.config.base_url);
        if self.http.post(&url).send_json(&policy).is_ok() {
            self.sent_policy = Some((now, policy));
        }
    }

    fn poll_afk(&mut self) {
        let status = self.afk.poll();
        let mins = self.settings.break_reminder_mins;
        let limit = Duration::from_secs(u64::from(mins) * 60);
        let active = matches!(status, AfkStatus::NotAfk);
        if self.breaks.check(Instant::now(), active, limit) {
            let body = format!("{} without a break.", minutes_text(mins.into()));
            (self.config.notify)("Time to stretch", &body);
        }
        if self.is_paused() {
            return;
        }
        let interval = self.config.poll_afk_interval.as_secs_f64();
        if let (Some(focus), AfkStatus::NotAfk) = (&mut self.focus, &status) {
            focus.add_active(self.front_app.as_deref(), interval);
            let session = &focus.session;
            // `session` keeps two sessions on the same task apart.
            let data = json!({
                "session": session.started_at,
                "task_id": session.task_id,
                "title": session.task_title,
            });
            self.client
                .heartbeat(&self.focus_bucket, data, pulsetime_for_poll(interval));
        }
        let status = match status {
            AfkStatus::Afk => "afk",
            AfkStatus::NotAfk => "not-afk",
        };
        self.client.heartbeat(
            &self.afk_bucket,
            json!({ "status": status }),
            pulsetime_for_poll(interval),
        );
    }

    fn reload_settings(&mut self) {
        // A file being edited by hand may be invalid for a moment: keep the last good one.
        if let Ok(settings) = ty_settings::load() {
            self.afk.set_timeout(settings.afk_timeout_secs);
            self.settings = settings;
        }
    }

    fn remind(&mut self) {
        match ty_settings::load_todos() {
            Ok(todos) => {
                let due = newly_due(&todos, Utc::now(), &mut self.sent);
                if let Some((title, body)) = reminder_text(&due) {
                    (self.config.notify)(&title, &body);
                }
            }
            Err(e) => eprintln!("could not read the to-do list: {e}"),
        }
    }

    fn update_today(&mut self) {
        let today = match fetch_today(
            &self.config.base_url,
            &self.window_bucket,
            &self.afk_bucket,
            &self.settings.day_start,
        ) {
            Ok(today) => today,
            Err(e) => {
                eprintln!("could not read today's activity: {e}");
                return;
            }
        };
        let total: f64 = today.iter().map(|s| s.secs()).sum();
        self.tray.update(|t| t.total = format_active_time(total));

        self.used_secs = self
            .settings
            .block_rules
            .iter()
            .filter(|r| r.daily_limit_mins.is_some())
            .map(|r| {
                let secs = today.iter().filter(|s| s.matches(&r.pattern)).map(|s| s.secs()).sum();
                (r.pattern.clone(), secs)
            })
            .collect();

        let goals = goals_today(&today, &self.settings.categories);
        self.tray.update(|t| t.goals = progress_line(&goals));
        let now = Utc::now();
        let day_start = ty_analytics::parse_day_start(&self.settings.day_start);
        let day = ty_analytics::date_for_time(now, day_start);
        for goal in goals.iter().filter(|g| g.crossed()) {
            // Changing a goal announces it again.
            let key = format!("goal:{day}:{}:{}", goal.name, goal.goal_mins);
            if self.sent.first_time(key, now) {
                let (title, body) = goal.notice();
                (self.config.notify)(&title, &body);
            }
        }
        if total >= 60.0
            && recap_due(Local::now().time(), &self.settings.recap_time)
            && self.sent.first_time(format!("recap:{}", Local::now().date_naive()), now)
        {
            let (title, body) = recap_text(&today, &goals);
            (self.config.notify)(&title, &body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fires_once_per_interval() {
        let t0 = Instant::now();
        let mut e = Every::new(Duration::from_secs(5));
        assert!(e.due(t0));
        assert!(!e.due(t0 + Duration::from_secs(4)));
        assert!(e.due(t0 + Duration::from_secs(5)));
        assert!(!e.due(t0 + Duration::from_secs(9)));
    }
}
