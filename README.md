# Tally

<p align="center">
  <strong>A lightweight, local-first Windows time tracker written in Rust, Tauri, and Svelte.</strong><br>
  Private, offline-resilient, fast, and designed to run quietly in your system tray without battery or memory drain.
</p>

---

## Overview

**Tally** automatically tracks your active window usage and idle time locally on Windows. It requires zero cloud accounts, sends no telemetry or personal data across the network, and stores everything in an embedded SQLite database on your machine.

It operates seamlessly as a background system tray utility with an embedded REST API and a native desktop UI built on Tauri v2 and Svelte.

---

## Features

- **Local-First & Private**: All data stays on your machine (`%APPDATA%\Tally\data\tally.db`). No servers, no tracking, no subscriptions.
- **Accurate Idle (AFK) Detection**: Uses Win32 `GetLastInputInfo` to differentiate active computer focus from idle/away time (customizable timeout, default 3 minutes).
- **Deep Windows Sensing**:
  - Interrogates active foreground windows every 1s via Win32 UI hooks.
  - Resolves actual application binaries through UWP container hosts (`ApplicationFrameHost.exe`).
  - Safely handles elevated, restricted, or empty desktop focus states.
- **Offline Resilient**:
  - In-memory event pulse merge reduces disk writes.
  - Queued heartbeats buffer to an offline disk queue if the database/server is busy or restarting.
- **System Tray Integration**:
  - Right-click tray menu displays real-time active hours for today (`Today: Xh Ym`, refreshed every minute).
  - One-click launch into the desktop dashboard.
  - Automatic autostart initialization on first launch (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
  - Clean shutdown flushing buffered heartbeats before process exit.
- **Interactive Dashboard (Tauri v2 + Svelte)**:
  - **Daily View**: 24-hour visual SVG timeline, breakdown of top applications, and 7-day / 30-day activity trends.
  - **Sites & Applications**: Deep drill-down into window titles, sub-tasks, and domains with fuzzy search powered by `nucleo`.
  - **Dark / Light Theme**: Native OS theme detection (`prefers-color-scheme`) with smooth styling.
  - **JSON Export**: Export raw events and computed metrics for custom analytics or backups.
- **ActivityWatch Compatible API**: Local REST server on `http://127.0.0.1:5600` compatible with ActivityWatch bucket and heartbeat endpoints (`/api/0/buckets`, `/heartbeat`, `/events`).

---

## Quick Start

### Option 1: Portable Windows Package (Zero Setup)

You can assemble a self-contained portable directory containing all release binaries:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-portable.ps1
```

This creates `dist/tidemark-portable/` containing:
- `tm-watcher.exe` — The background system tray process and sensing engine.
- `tm-server.exe` — The standalone SQLite HTTP storage server.
- `tidemark-ui.exe` — The native Tauri desktop dashboard (with embedded frontend).
- `README.md`

#### Running:
1. Double-click `tm-watcher.exe` in `dist/tidemark-portable/`.
2. Look for the blue Tally icon in your Windows notification tray (taskbar bottom-right).
3. Right-click the tray icon and select **Open the UI** (or left-click the icon).

> [!TIP]
> `tm-watcher.exe` automatically spawns and manages `tm-server.exe` under the hood if it isn't already running. When you click **Quit** in the tray, both stop cleanly after flushing heartbeats.

---

## Architecture

Tally is organized as a Cargo workspace with modular crates separating low-level Win32 APIs, storage, server protocols, analytics, and presentation:

```
Tally/
├── crates/
│   ├── ty-types/       # Core domain types (Bucket, Event, Heartbeat, Range)
│   ├── ty-winwatch/    # Win32 foreground window & UWP process sensing
│   ├── ty-afk/         # Win32 GetLastInputInfo idle detection
│   ├── ty-merge/       # Pulse-time heartbeat merging algorithm
│   ├── ty-store/       # SQLite storage engine with WAL mode and indexing
│   ├── ty-server/      # Local Axum REST server (127.0.0.1:5600)
│   ├── ty-client/      # Resilient HTTP client with local disk retry queue
│   ├── ty-analytics/   # Pure analytics engine (time slicing, timelines, fuzzy search)
│   ├── ty-settings/    # JSON settings manager with %APPDATA% expansion
│   ├── ty-tray/        # Windows system tray menu, loop, and autostart registry
│   └── ty-watcher/     # Unified background daemon orchestrating sensing, server & tray
├── ui/                 # Frontend dashboard (Tauri v2 + Svelte + Vite + Chart.js)
├── scripts/            # Packaging and test utilities
└── docs/               # Architecture contracts and specifications
```

```mermaid
flowchart TD
    UserInput[User Activity / Keyboard / Mouse] --> WinWatch[ty-winwatch & ty-afk]
    WinWatch --> Watcher[tm-watcher Daemon]
    Watcher --> ClientQueue[ty-client Disk Queue]
    ClientQueue -->|Heartbeat HTTP| Server[tm-server :5600]
    Server --> Storage[(SQLite tally.db)]
    Storage --> Analytics[ty-analytics Engine]
    Analytics --> UI[tidemark-ui Desktop App]
    Watcher -.->|Tray Menu Updates| SystemTray[Windows System Tray]
```

---

## Development & Build

### Prerequisites

- **Windows 10 / 11**
- **Rust toolchain** (1.78+ recommended): [rustup.rs](https://rustup.rs)
- **Node.js** (v18+) & **npm**: [nodejs.org](https://nodejs.org)
- **WebView2** (installed by default on Windows 10/11)

### Building the Workspace

Clone the repository and test all Rust crates:

```powershell
# Run the entire workspace test suite
cargo test --workspace
```

### Running the Diagnostic Window Tracker

To verify that active window titles, process names, and UWP apps are detected accurately on your machine:

```powershell
cargo run -p ty-winwatch --example print_window
```
*(Switch windows across browsers, editors, and terminal windows to see live events output in real time).*

### Running UI in Development Mode

You can run the Svelte desktop application in development mode with hot-reload:

```powershell
cd ui
npm install
npm run tauri dev
```

---

## Configuration

Tally configuration is loaded on startup from `%APPDATA%\Tally\settings.json`. If it does not exist, a default file is created automatically:

```json
{
  "afk_timeout_secs": 180,
  "day_start": "00:00",
  "port": 5600,
  "extension_origins": [],
  "data_dir": "%APPDATA%\\Tally\\data"
}
```

### Config Options:
- `afk_timeout_secs`: Seconds of user inactivity before switching to idle state (default: `180`). Changes take effect within 10s without restarting the watcher.
- `day_start`: Time string (e.g. `"00:00"` or `"04:00"`) defining when a new 24-hour reporting day begins. Useful if you work past midnight.
- `port`: Local port for `tm-server` (default: `5600`).
- `data_dir`: Directory for the SQLite database (`tally.db`) and client retry queue.

---

## REST API Overview

`tm-server` provides an ActivityWatch-compatible API bound strictly to `127.0.0.1`:

| Method | Endpoint | Description |
|---|---|---|
| `GET` | `/api/0/info` | Server status, hostname, version, and supported methods |
| `GET` | `/api/0/buckets` | List all registered event buckets |
| `POST` | `/api/0/buckets/<id>` | Create or register a bucket |
| `DELETE` | `/api/0/buckets/<id>` | Delete a bucket and its events |
| `POST` | `/api/0/buckets/<id>/heartbeat?pulsetime=<secs>` | Send a heartbeat event (merged automatically) |
| `GET` | `/api/0/buckets/<id>/events?start=&end=&limit=` | Query events for a time window |
| `GET` | `/api/0/buckets/<id>/events/count` | Total count of events in a bucket |

---

## Roadmap

- [x] Phase 1: Core Rust architecture (`ty-types`, `ty-store`, `ty-merge`, `ty-server`, `ty-client`, `ty-analytics`).
- [x] Phase 2: Windows native watcher (`ty-winwatch`, `ty-afk`, system tray, autostart, portable packaging).
- [x] Phase 3: Tauri v2 desktop UI (timeline, search, daily breakdown, dark theme).
- [ ] **Browser URL Tracking Extension**: Integration with Chrome and Firefox extensions for domain/tab tracking.
- [ ] **Custom Rules & Categorization**: Automatic tagging (e.g. Work, Communication, Entertainment, Development) based on regex and rules.
- [ ] **Privacy Filters**: Automatic title masking, domain ignore lists, and incognito suppression.
- [ ] **SetWinEventHook**: Event-driven window hooks alongside active polling.
