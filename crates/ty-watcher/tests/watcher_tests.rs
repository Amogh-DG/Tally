use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use tempfile::tempdir;
use ty_server::{run as run_server, ServerConfig};
use ty_watcher::{
    afk_bucket_id, compute_today_range, enable_autostart_with_marker, format_active_time,
    probe_port, sanitize_hostname, spawn_watcher_loop, window_bucket_id, PortOwner, TrayUpdater,
    WatcherConfig,
};

fn get_free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

#[test]
fn test_hostname_sanitization_and_bucket_naming() {
    assert_eq!(sanitize_hostname("laptop 123"), "laptop-123");
    assert_eq!(sanitize_hostname("  workstation   pc  "), "workstation-pc");
    assert_eq!(sanitize_hostname(""), "localhost");
    assert_eq!(sanitize_hostname("   "), "localhost");
    assert_eq!(sanitize_hostname("myhost"), "myhost");

    assert_eq!(
        window_bucket_id("laptop-123"),
        "aw-watcher-window_laptop-123"
    );
    assert_eq!(afk_bucket_id("laptop-123"), "aw-watcher-afk_laptop-123");
}

#[test]
fn test_autostart_marker_file() {
    let temp_dir = tempdir().expect("temp dir");
    let marker = temp_dir.path().join(".autostart_initialized");

    assert!(!marker.exists());
    let enabled1 = enable_autostart_with_marker(&marker, || {}).expect("enable 1");
    assert!(enabled1);
    assert!(marker.exists());

    let enabled2 = enable_autostart_with_marker(&marker, || {}).expect("enable 2");
    assert!(!enabled2);
}

#[test]
fn test_active_time_formatting() {
    assert_eq!(format_active_time(0.0), "Today: 0m");
    assert_eq!(format_active_time(30.0), "Today: 0m");
    assert_eq!(format_active_time(60.0), "Today: 1m");
    assert_eq!(format_active_time(3540.0), "Today: 59m");
    assert_eq!(format_active_time(3600.0), "Today: 1h 0m");
    assert_eq!(format_active_time(13320.0), "Today: 3h 42m");
}

#[test]
fn test_compute_today_range() {
    let range = compute_today_range("00:00");
    let duration = range.end - range.start;
    assert_eq!(duration.num_hours(), 24);
}

#[test]
fn test_watcher_lifecycle_and_flush_on_stop() {
    let port = get_free_port();
    let temp = tempdir().expect("temp dir");
    // The loop reads settings from %APPDATA%: keep it away from the real ones.
    std::env::set_var("APPDATA", temp.path());
    let data_dir = temp.path().join("server_data");
    let queue_dir = temp.path().join("client_queue");

    // 1. Start server
    let server_handle = run_server(ServerConfig {
        port,
        data_dir,
        extension_origins: Vec::new(),
    });

    let base_url = format!("http://127.0.0.1:{}", port);
    let host = "test-host".to_string();
    let paused = Arc::new(AtomicBool::new(false));

    assert_eq!(probe_port(&base_url), PortOwner::Tally);
    assert_eq!(probe_port(&format!("http://127.0.0.1:{}", get_free_port())), PortOwner::Nobody);

    // 2. Spawn watcher with fast intervals
    let config = WatcherConfig {
        base_url: base_url.clone(),
        queue_dir,
        hostname: host.clone(),
        settings: ty_settings::Settings::default(),
        poll_window_interval: Duration::from_millis(50),
        poll_afk_interval: Duration::from_millis(100),
        settings_interval: Duration::from_millis(200),
        active_time_interval: Duration::from_millis(300),
        notify: |_, _| {},
    };

    ty_settings::start_focus(25, Some("t1".into()), Some("Essay".into())).unwrap();
    let tray = TrayUpdater::default();
    let mut watcher = spawn_watcher_loop(config, Arc::clone(&paused), tray.clone());

    // Let it run to send heartbeats and query active time
    std::thread::sleep(Duration::from_millis(400));

    assert_eq!(tray.state().focus.as_deref(), Some("25m left"));

    let policy_url = format!("{base_url}/api/0/tally/browser-policy");
    let policy: ty_types::BrowserPolicy =
        ureq::get(&policy_url).call().unwrap().into_json().unwrap();
    assert_eq!(policy, ty_types::BrowserPolicy::default());

    // 3. Stop watcher -> triggers client.shutdown() which flushes queue!
    watcher.stop();

    // 4. Verify heartbeats reached the server
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(2))
        .build();

    let afk_url = format!("{}/api/0/buckets/aw-watcher-afk_{}/events", base_url, host);
    let afk_resp = agent.get(&afk_url).call().expect("get afk events");
    assert_eq!(afk_resp.status(), 200);

    let afk_events: Vec<ty_types::Event> = afk_resp.into_json().expect("parse afk events");
    assert!(!afk_events.is_empty(), "AFK events should be flushed to server on stop");

    // 5. While paused, nothing is recorded
    let paused_host = "paused-host".to_string();
    let config = WatcherConfig {
        base_url: base_url.clone(),
        queue_dir: temp.path().join("paused_queue"),
        hostname: paused_host.clone(),
        poll_window_interval: Duration::from_millis(50),
        poll_afk_interval: Duration::from_millis(50),
        notify: |_, _| {},
        ..WatcherConfig::default()
    };
    let mut watcher = spawn_watcher_loop(
        config,
        Arc::new(AtomicBool::new(true)),
        TrayUpdater::default(),
    );
    std::thread::sleep(Duration::from_millis(400));
    watcher.stop();
    for bucket in [afk_bucket_id(&paused_host), window_bucket_id(&paused_host)] {
        let url = format!("{base_url}/api/0/buckets/{bucket}/events");
        let events: Vec<ty_types::Event> = agent.get(&url).call().unwrap().into_json().unwrap();
        assert!(events.is_empty(), "{bucket} recorded while paused");
    }

    // 6. Clean server shutdown
    server_handle.shutdown();
}
