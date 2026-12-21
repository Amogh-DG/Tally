use std::path::{Path, PathBuf};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

mod state;
pub use state::{
    load_focus, load_todos, save_focus, save_todos, start_focus, FocusSession, Todo,
};

pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// 5600 belongs to ActivityWatch, so Tally uses its own port.
pub const DEFAULT_PORT: u16 = 5610;
const ACTIVITYWATCH_PORT: u16 = 5600;
const SETTINGS_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 0 when missing: a file written before versioning, see `migrate`.
    #[serde(default)]
    pub version: u32,
    pub afk_timeout_secs: u64,
    pub day_start: String,
    pub port: u16,
    pub extension_origins: Vec<String>,
    pub data_dir: PathBuf,
    /// Windows matching any of these are never recorded.
    pub private_patterns: Vec<String>,
    pub block_rules: Vec<BlockRule>,
    /// First category with a matching pattern wins.
    pub categories: Vec<Category>,
    /// Minutes at the PC before a break reminder. 0 = off.
    pub break_reminder_mins: u32,
    /// "HH:MM" of the daily recap. Empty = off.
    pub recap_time: String,
}

/// Blocked during focus sessions, and outside them once the daily limit is used up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockRule {
    pub pattern: String,
    pub daily_limit_mins: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalKind {
    #[default]
    AtLeast,
    AtMost,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Category {
    pub name: String,
    pub patterns: Vec<String>,
    /// Minutes per day, or no goal.
    pub goal_mins: Option<u32>,
    pub goal_kind: GoalKind,
}

fn default_categories() -> Vec<Category> {
    let category = |name: &str, patterns: &[&str]| Category {
        name: name.to_string(),
        patterns: patterns.iter().map(|p| p.to_string()).collect(),
        ..Category::default()
    };
    vec![
        category(
            "Work",
            &[
                "code.exe", "cursor.exe", "devenv.exe", "windowsterminal.exe", "github",
                "stackoverflow.com", "winword.exe", "excel.exe", "powerpnt.exe", "docs.google.com",
            ],
        ),
        category(
            "Social",
            &["discord", "whatsapp", "telegram", "reddit", "instagram", "facebook", "tiktok", "x.com"],
        ),
        category("Video", &["youtube", "netflix", "twitch", "primevideo.com", "vlc.exe"]),
        category("Games", &["steam", "epicgames", "minecraft", "roblox"]),
    ]
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            afk_timeout_secs: 180,
            day_start: "00:00".to_string(),
            port: DEFAULT_PORT,
            extension_origins: Vec::new(),
            data_dir: PathBuf::from(r"%APPDATA%\Tally\data"),
            private_patterns: Vec::new(),
            block_rules: Vec::new(),
            categories: default_categories(),
            break_reminder_mins: 90,
            recap_time: "21:00".to_string(),
        }
    }
}

impl Settings {
    /// Returns `data_dir` with environment variables like `%APPDATA%` expanded.
    pub fn resolved_data_dir(&self) -> PathBuf {
        expand_path(&self.data_dir)
    }

    /// Moves files written by older versions forward. Returns true if anything changed.
    fn migrate(&mut self) -> bool {
        if self.version >= SETTINGS_VERSION {
            return false;
        }
        if self.port == ACTIVITYWATCH_PORT {
            self.port = DEFAULT_PORT;
        }
        self.version = SETTINGS_VERSION;
        true
    }
}

/// Expands `%APPDATA%`, `%LOCALAPPDATA%`, and `%USERPROFILE%` placeholders in a path.
pub fn expand_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    let mut expanded = raw.into_owned();

    if expanded.contains("%APPDATA%") {
        let appdata = default_appdata_dir();
        expanded = expanded.replace("%APPDATA%", &appdata.to_string_lossy());
    }
    if expanded.contains("%LOCALAPPDATA%") {
        if let Some(val) = std::env::var_os("LOCALAPPDATA") {
            expanded = expanded.replace("%LOCALAPPDATA%", &val.to_string_lossy());
        }
    }
    if expanded.contains("%USERPROFILE%") {
        if let Some(val) = std::env::var_os("USERPROFILE") {
            expanded = expanded.replace("%USERPROFILE%", &val.to_string_lossy());
        }
    }

    PathBuf::from(expanded)
}

fn default_appdata_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata);
        }
        if let Some(userprofile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(userprofile).join("AppData").join("Roaming");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config");
        }
    }
    PathBuf::from(".")
}

/// Returns the default path to the settings file (`%APPDATA%\Tally\settings.json` on Windows).
pub fn settings_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Tally").join("settings.json");
        }
        if let Some(userprofile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(userprofile)
                .join("AppData")
                .join("Roaming")
                .join("Tally")
                .join("settings.json");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".tally").join("settings.json");
        }
    }
    PathBuf::from("settings.json")
}

/// Reads a JSON file, returning `T::default()` if it does not exist.
pub fn read_json<T: DeserializeOwned + Default>(path: impl AsRef<Path>) -> Result<T, Error> {
    match std::fs::read_to_string(path) {
        Ok(content) => Ok(serde_json::from_str(&content)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}

/// Writes a JSON file through a temporary file, so the other process never reads half a file.
pub fn write_json<T: Serialize>(path: impl AsRef<Path>, value: &T) -> Result<(), Error> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_string_pretty(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Loads settings from the default settings path.
/// If the file is missing, creates it with default settings and returns them.
pub fn load() -> Result<Settings, Error> {
    load_from_path(settings_path())
}

/// Saves settings to the default settings path.
pub fn save(settings: &Settings) -> Result<(), Error> {
    save_to_path(settings, settings_path())
}

/// Loads settings from a specific path.
/// If the file does not exist, writes the default settings to the path and returns them.
/// Tolerates missing fields (fills from defaults) and extra fields in JSON.
pub fn load_from_path(path: impl AsRef<Path>) -> Result<Settings, Error> {
    let path = path.as_ref();
    let is_new = !path.exists();
    let mut settings: Settings = read_json(path)?;
    if settings.migrate() || is_new {
        save_to_path(&settings, path)?;
    }
    Ok(settings)
}

/// Saves settings to a specific path, creating any missing parent directories.
pub fn save_to_path(settings: &Settings, path: impl AsRef<Path>) -> Result<(), Error> {
    write_json(path, settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct TempFileGuard {
        path: PathBuf,
    }

    impl TempFileGuard {
        fn new(name: &str) -> Self {
            let mut path = std::env::temp_dir();
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            path.push(format!("tally_test_{}_{}.json", name, nonce));
            Self { path }
        }
    }

    impl Drop for TempFileGuard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    #[test]
    fn test_defaults() {
        let settings = Settings::default();
        assert_eq!(settings.afk_timeout_secs, 180);
        assert_eq!(settings.day_start, "00:00");
        assert_eq!(settings.port, DEFAULT_PORT);
        assert!(settings.extension_origins.is_empty());
        assert_eq!(settings.data_dir, PathBuf::from(r"%APPDATA%\Tally\data"));
    }

    #[test]
    fn test_load_creates_default_when_missing() {
        let guard = TempFileGuard::new("missing_file");
        assert!(!guard.path.exists());

        let loaded = load_from_path(&guard.path).expect("should create and load defaults");
        assert_eq!(loaded, Settings::default());
        assert!(guard.path.exists());

        // Second load returns the saved file content
        let reloaded = load_from_path(&guard.path).expect("should reload saved settings");
        assert_eq!(reloaded, Settings::default());
    }

    #[test]
    fn test_round_trip() {
        let guard = TempFileGuard::new("round_trip");
        let custom = Settings {
            afk_timeout_secs: 300,
            day_start: "04:00".to_string(),
            port: 5700,
            extension_origins: vec!["moz-extension://test-id".to_string()],
            data_dir: PathBuf::from("D:\\custom\\tally\\data"),
            private_patterns: vec!["bank".to_string()],
            ..Settings::default()
        };

        save_to_path(&custom, &guard.path).expect("save should succeed");
        let loaded = load_from_path(&guard.path).expect("load should succeed");
        assert_eq!(loaded, custom);
    }

    #[test]
    fn test_missing_fields_tolerated() {
        let guard = TempFileGuard::new("missing_fields");
        // JSON missing afk_timeout_secs, day_start, extension_origins, and data_dir
        let partial_json = r#"{
            "port": 8080
        }"#;
        fs::write(&guard.path, partial_json).expect("write file");

        let loaded = load_from_path(&guard.path).expect("should deserialize with defaults for missing fields");
        assert_eq!(loaded.port, 8080);
        assert_eq!(loaded.afk_timeout_secs, 180);
        assert_eq!(loaded.day_start, "00:00");
        assert!(loaded.extension_origins.is_empty());
        assert_eq!(loaded.data_dir, PathBuf::from(r"%APPDATA%\Tally\data"));
    }

    #[test]
    fn test_extra_fields_tolerated() {
        let guard = TempFileGuard::new("extra_fields");
        // JSON containing unexpected fields
        let extra_json = r#"{
            "port": 5700,
            "afk_timeout_secs": 240,
            "day_start": "01:00",
            "extension_origins": [],
            "data_dir": "%APPDATA%\\Tally\\data",
            "unknown_bool": true,
            "extra_object": { "a": 1, "b": "c" },
            "obsolete_field": 12345
        }"#;
        fs::write(&guard.path, extra_json).expect("write file");

        let loaded = load_from_path(&guard.path).expect("should ignore extra fields");
        assert_eq!(loaded.port, 5700);
        assert_eq!(loaded.afk_timeout_secs, 240);
        assert_eq!(loaded.day_start, "01:00");
    }

    #[test]
    fn test_old_default_port_migrates_once() {
        let guard = TempFileGuard::new("migrate");
        fs::write(&guard.path, r#"{"port": 5600, "afk_timeout_secs": 240}"#).unwrap();
        let loaded = load_from_path(&guard.path).unwrap();
        assert_eq!((loaded.port, loaded.afk_timeout_secs), (DEFAULT_PORT, 240));

        // Someone who picks 5600 afterwards keeps it.
        save_to_path(&Settings { port: 5600, ..loaded }, &guard.path).unwrap();
        assert_eq!(load_from_path(&guard.path).unwrap().port, 5600);
    }

    #[test]
    fn test_corrupt_file_is_an_error_and_left_alone() {
        let guard = TempFileGuard::new("corrupt");
        fs::write(&guard.path, "{ nope").unwrap();
        assert!(load_from_path(&guard.path).is_err());
        assert_eq!(fs::read_to_string(&guard.path).unwrap(), "{ nope");
    }

    #[test]
    fn test_matches_fixture() {
        let fixture_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("docs")
            .join("fixtures")
            .join("settings.json");

        if fixture_path.exists() {
            let content = fs::read_to_string(&fixture_path).expect("read fixture");
            let parsed: Settings = serde_json::from_str(&content).expect("parse fixture");
            assert_eq!(parsed, Settings::default());
        }
    }

    #[test]
    fn test_resolved_data_dir_expands_appdata() {
        let settings = Settings::default();
        let resolved = settings.resolved_data_dir();
        assert!(!resolved.to_string_lossy().contains("%APPDATA%"));
        assert!(resolved.ends_with(Path::new("Tally").join("data")));
    }
}
