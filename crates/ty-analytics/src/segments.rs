//! Active time split into pieces with one app, title and url each, and rules matched against them.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ty_settings::Category;
use ty_types::Event;

use crate::{get_active_window_chunks, is_browser, TimeRange};

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub app: String,
    pub title: String,
    /// Empty unless the browser extension reported the page.
    pub url: String,
}

impl Segment {
    pub fn secs(&self) -> f64 {
        (self.end - self.start).num_milliseconds() as f64 / 1000.0
    }

    pub fn matches(&self, pattern: &str) -> bool {
        pattern_matches(pattern, &self.app, &self.title, &self.url)
    }
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    host.split(':').next().unwrap_or("")
}

/// Matches a user-written pattern. `extension/` implements the same rules in JavaScript.
pub fn pattern_matches(pattern: &str, app: &str, title: &str, url: &str) -> bool {
    let p = pattern.trim().to_lowercase();
    if p.is_empty() {
        return false;
    }
    if title.to_lowercase().contains(&p) {
        return true;
    }
    let (app, url) = (app.to_lowercase(), url.to_lowercase());
    if p.contains('/') {
        return url.contains(&p);
    }
    let host = host(&url);
    if p.contains('.') {
        // Whole names only: "x.com" must not match "netflix.com".
        return app == p || host == p || host.ends_with(&format!(".{p}"));
    }
    app.contains(&p) || host.contains(&p)
}

/// Splits active time at every window, page and idle change.
pub fn build_segments(
    window_events: &[Event],
    afk_events: &[Event],
    web_events: &[Event],
    range: &TimeRange,
) -> Vec<Segment> {
    let mut web: Vec<(DateTime<Utc>, DateTime<Utc>, &str, &str)> = web_events
        .iter()
        .filter(|e| e.duration > 0.0)
        .map(|e| {
            let text = |key| e.data.get(key).and_then(|v| v.as_str()).unwrap_or("");
            (e.timestamp, e.end_time(), text("url"), text("title"))
        })
        .collect();
    web.sort_by_key(|w| w.0);

    let mut segments = Vec::new();
    let mut first = 0;
    for chunk in get_active_window_chunks(window_events, afk_events, range) {
        let mut cursor = chunk.start;
        let mut push = |start, end, title: &str, url: &str| {
            if start < end {
                segments.push(Segment {
                    start,
                    end,
                    app: chunk.app.clone(),
                    title: title.to_string(),
                    url: url.to_string(),
                });
            }
        };
        if is_browser(&chunk.app) {
            // Chunks are sorted, so pages that ended before this one are done for good.
            while first < web.len() && web[first].1 <= chunk.start {
                first += 1;
            }
            for &(start, end, url, title) in web[first..].iter().take_while(|w| w.0 < chunk.end) {
                let (start, end) = (start.max(cursor), end.min(chunk.end));
                if start < end {
                    push(cursor, start, &chunk.title, "");
                    push(start, end, if title.is_empty() { &chunk.title } else { title }, url);
                    cursor = end;
                }
            }
        }
        push(cursor, chunk.end, &chunk.title, "");
    }
    segments
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoryTime {
    pub name: String,
    pub secs: f64,
}

/// Time per category, in the given order. The first matching category wins; the rest is "Other".
pub fn category_times(segments: &[Segment], categories: &[Category]) -> Vec<CategoryTime> {
    let mut times: Vec<CategoryTime> = categories
        .iter()
        .map(|c| c.name.as_str())
        .chain(["Other"])
        .map(|name| CategoryTime { name: name.to_string(), secs: 0.0 })
        .collect();
    for segment in segments {
        let index = categories
            .iter()
            .position(|c| c.patterns.iter().any(|p| segment.matches(p)))
            .unwrap_or(categories.len());
        times[index].secs += segment.secs();
    }
    times
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + secs, 0).unwrap()
    }

    fn event(start: i64, secs: f64, data: serde_json::Value) -> Event {
        Event::new(at(start), secs, data)
    }

    #[test]
    fn patterns_follow_the_contract() {
        let hit = |p, app, title, url| pattern_matches(p, app, title, url);
        assert!(hit(" YouTube ", "firefox.exe", "Cats - YouTube", ""));
        assert!(hit("youtube", "firefox.exe", "", "https://www.youtube.com/watch?v=1"));
        assert!(!hit("youtube", "firefox.exe", "Search", "https://example.com/?q=youtube"));
        assert!(hit("discord", "Discord.exe", "", ""));
        assert!(hit("code.exe", "Code.exe", "", ""));
        assert!(!hit("code.exe", "vscode.exe", "", ""));
        assert!(hit("x.com", "firefox.exe", "", "https://x.com/home"));
        assert!(hit("x.com", "firefox.exe", "", "https://user@mobile.x.com:443?a"));
        assert!(!hit("x.com", "firefox.exe", "", "https://netflix.com/x.com"));
        assert!(hit("reddit.com/r/games", "firefox.exe", "", "https://www.reddit.com/r/Games/top"));
        assert!(!hit("", "a", "b", "c"));
        assert!(!hit("  ", "a", "b  c", "c"));
    }

    #[test]
    fn segments_split_browser_time_by_page_and_skip_idle() {
        let window = [
            event(0, 60.0, json!({"app": "code.exe", "title": "main.rs"})),
            event(60, 60.0, json!({"app": "firefox.exe", "title": "Firefox"})),
        ];
        let afk = [event(0, 110.0, json!({"status": "not-afk"}))];
        let web = [
            // Belongs to code.exe time as well: only the browser part may count.
            event(50, 30.0, json!({"url": "https://github.com/a", "title": "a"})),
            event(90, 100.0, json!({"url": "https://youtube.com/b", "title": ""})),
        ];
        let range = TimeRange { start: at(0), end: at(1000) };
        let got: Vec<_> = build_segments(&window, &afk, &web, &range)
            .into_iter()
            .map(|s| (s.secs(), s.title.clone(), s.url.clone()))
            .collect();
        let row = |secs: f64, title: &str, url: &str| (secs, title.to_string(), url.to_string());
        assert_eq!(
            got,
            [
                row(60.0, "main.rs", ""),
                row(20.0, "a", "https://github.com/a"),
                row(10.0, "Firefox", ""),
                row(20.0, "Firefox", "https://youtube.com/b"),
            ]
        );
    }

    #[test]
    fn first_matching_category_wins_and_totals_add_up() {
        let category = |name: &str, patterns: &[&str]| Category {
            name: name.into(),
            patterns: patterns.iter().map(|p| p.to_string()).collect(),
            ..Default::default()
        };
        let segment = |secs, title: &str| Segment {
            start: at(0),
            end: at(secs),
            app: "firefox.exe".into(),
            title: title.into(),
            url: String::new(),
        };
        let times = category_times(
            &[segment(10, "GitHub"), segment(20, "YouTube on GitHub"), segment(5, "News")],
            &[category("Work", &["github"]), category("Video", &["youtube"])],
        );
        let secs: Vec<_> = times.iter().map(|t| (t.name.as_str(), t.secs)).collect();
        assert_eq!(secs, [("Work", 30.0), ("Video", 0.0), ("Other", 5.0)]);
    }
}
