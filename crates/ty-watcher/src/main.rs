// No console window: closing it would kill the tracker.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> Result<(), Box<dyn std::error::Error>> {
    ty_watcher::run_main()
}
