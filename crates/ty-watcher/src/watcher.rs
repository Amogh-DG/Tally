use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::json;
use ty_afk::{AfkMonitor, AfkStatus};
use ty_analytics::pattern_matches;
use ty_client::{Client, ClientConfig};
use ty_merge::pulsetime_for_poll;
use ty_settings::Settings;
use ty_types::BucketSpec;
use ty_winwatch::WindowWatcher;

use crate::active_time::{fetch_today, format_active_time};
use crate::hostname::{afk_bucket_id, window_bucket_id};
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
    windows: WindowWatcher,
    afk: AfkMonitor,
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
            windows: WindowWatcher::new(),
            afk: AfkMonitor::new(config.settings.afk_timeout_secs),
            config,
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
                self.poll_window();
            }
            if afk_poll.due(now) {
                self.poll_afk();
            }
            if settings_poll.due(now) {
                self.reload_settings();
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

    fn poll_window(&mut self) {
        let paused = self.is_paused();
        self.tray.update(|t| t.paused = paused);
        let Some(sample) = self.windows.poll() else {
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

    fn poll_afk(&mut self) {
        let status = self.afk.poll();
        if self.is_paused() {
            return;
        }
        let status = match status {
            AfkStatus::Afk => "afk",
            AfkStatus::NotAfk => "not-afk",
        };
        let pulsetime = pulsetime_for_poll(self.config.poll_afk_interval.as_secs_f64());
        self.client
            .heartbeat(&self.afk_bucket, json!({ "status": status }), pulsetime);
    }

    fn reload_settings(&mut self) {
        // A file being edited by hand may be invalid for a moment: keep the last good one.
        if let Ok(settings) = ty_settings::load() {
            self.afk.set_timeout(settings.afk_timeout_secs);
            self.settings = settings;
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
