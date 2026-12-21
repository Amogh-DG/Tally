use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::cell::RefCell;
#[cfg(windows)]
use tray_icon::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    Icon, TrayIcon, TrayIconBuilder,
};

const MENU_ID_OPEN_UI: &str = "open_ui";
const MENU_ID_STOP_FOCUS: &str = "stop_focus";
const MENU_ID_PAUSE: &str = "pause";
const MENU_ID_QUIT: &str = "quit";
/// Followed by the number of minutes.
const MENU_ID_FOCUS_PREFIX: &str = "focus_";
const FOCUS_MINUTES: [u32; 3] = [25, 45, 90];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenUi,
    StartFocus(u32),
    StopFocus,
    TogglePause,
    Quit,
}

fn parse_action(id: &str) -> Option<TrayAction> {
    Some(match id {
        MENU_ID_OPEN_UI => TrayAction::OpenUi,
        MENU_ID_STOP_FOCUS => TrayAction::StopFocus,
        MENU_ID_PAUSE => TrayAction::TogglePause,
        MENU_ID_QUIT => TrayAction::Quit,
        _ => TrayAction::StartFocus(id.strip_prefix(MENU_ID_FOCUS_PREFIX)?.parse().ok()?),
    })
}

/// What the tray shows. Written by the sensing thread, drawn by the tray thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayState {
    pub total: String,
    /// Progress on today's goals, if any are set.
    pub goals: Option<String>,
    /// Time left in the running focus session, for example "24m left".
    pub focus: Option<String>,
    pub paused: bool,
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            total: "Today: --".to_string(),
            goals: None,
            focus: None,
            paused: false,
        }
    }
}

impl TrayState {
    fn tooltip(&self) -> String {
        if self.paused {
            "Tally: tracking paused".to_string()
        } else if let Some(left) = &self.focus {
            format!("Tally: focus, {left}")
        } else {
            format!("Tally\n{}", self.total)
        }
    }
}

/// A cloneable, thread-safe handle to update the tray from background threads.
#[derive(Clone, Default)]
pub struct TrayUpdater(Arc<Mutex<TrayState>>);

impl TrayUpdater {
    pub fn update(&self, change: impl FnOnce(&mut TrayState)) {
        if let Ok(mut state) = self.0.lock() {
            change(&mut state);
        }
    }

    pub fn state(&self) -> TrayState {
        self.0.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// Hosts the notification icon and its menu.
pub struct TrayManager {
    updater: TrayUpdater,
    on_action: Arc<dyn Fn(TrayAction) + Send + Sync>,
}

impl TrayManager {
    pub fn new(on_action: impl Fn(TrayAction) + Send + Sync + 'static) -> Self {
        Self {
            updater: TrayUpdater::default(),
            on_action: Arc::new(on_action),
        }
    }

    pub fn updater(&self) -> TrayUpdater {
        self.updater.clone()
    }

    /// Shows the icon and runs its message loop on this thread until Quit is chosen.
    pub fn run(self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, GetMessageW, KillTimer, PostQuitMessage, SetTimer,
                TranslateMessage, MSG,
            };

            let on_menu = Arc::clone(&self.on_action);
            tray_icon::menu::MenuEvent::set_event_handler(Some(
                move |event: tray_icon::menu::MenuEvent| {
                    if let Some(action) = parse_action(event.id().as_ref()) {
                        on_menu(action);
                        if action == TrayAction::Quit {
                            unsafe { PostQuitMessage(0) };
                        }
                    }
                },
            ));

            let on_click = Arc::clone(&self.on_action);
            tray_icon::TrayIconEvent::set_event_handler(Some(
                move |event: tray_icon::TrayIconEvent| {
                    if let tray_icon::TrayIconEvent::Click {
                        button: tray_icon::MouseButton::Left,
                        button_state: tray_icon::MouseButtonState::Up,
                        ..
                    } = event
                    {
                        on_click(TrayAction::OpenUi);
                    }
                },
            ));

            TRAY.with(|t| *t.borrow_mut() = Some(TrayMenu::new(self.updater.clone())));
            let timer_id = unsafe { SetTimer(0, 0, 1000, Some(timer_callback)) };

            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                KillTimer(0, timer_id);
            }
            TRAY.with(|t| *t.borrow_mut() = None);
        }
    }
}

/// The live menu. Menu items may only be touched from the thread that made them.
#[cfg(windows)]
struct TrayMenu {
    updater: TrayUpdater,
    shown: TrayState,
    icon: Option<TrayIcon>,
    total: MenuItem,
    goals: MenuItem,
    stop_focus: MenuItem,
    pause: MenuItem,
}

#[cfg(windows)]
impl TrayMenu {
    fn new(updater: TrayUpdater) -> Self {
        let shown = TrayState::default();
        let item = |id: &str, text: &str, enabled| MenuItem::with_id(id, text, enabled, None);

        let total = item("total_time", &shown.total, false);
        let goals = item("goals", NO_GOALS, false);
        let start_focus = Submenu::new("Start focus session", true);
        for minutes in FOCUS_MINUTES {
            let id = format!("{MENU_ID_FOCUS_PREFIX}{minutes}");
            let _ = start_focus.append(&item(&id, &format!("{minutes} minutes"), true));
        }
        let stop_focus = item(MENU_ID_STOP_FOCUS, STOP_FOCUS_IDLE, false);
        let pause = item(MENU_ID_PAUSE, PAUSE, true);

        let menu = Menu::new();
        let _ = menu.append_items(&[
            &item(MENU_ID_OPEN_UI, "Open Tally", true),
            &total,
            &goals,
            &PredefinedMenuItem::separator(),
            &start_focus,
            &stop_focus,
            &PredefinedMenuItem::separator(),
            &pause,
            &item(MENU_ID_QUIT, "Quit", true),
        ]);

        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(shown.tooltip());
        if let Some(icon) = square_icon(ACTIVE_COLOR) {
            builder = builder.with_icon(icon);
        }
        let icon = builder.build().ok();
        Self { updater, shown, icon, total, goals, stop_focus, pause }
    }

    fn refresh(&mut self) {
        let state = self.updater.state();
        if state == self.shown {
            return;
        }
        self.total.set_text(&state.total);
        self.goals.set_text(state.goals.as_deref().unwrap_or(NO_GOALS));
        match &state.focus {
            Some(left) => self.stop_focus.set_text(format!("Stop focus session ({left})")),
            None => self.stop_focus.set_text(STOP_FOCUS_IDLE),
        }
        self.stop_focus.set_enabled(state.focus.is_some());
        self.pause.set_text(if state.paused { "Resume tracking" } else { PAUSE });
        if let Some(icon) = &self.icon {
            let _ = icon.set_tooltip(Some(state.tooltip()));
            if state.paused != self.shown.paused {
                let color = if state.paused { PAUSED_COLOR } else { ACTIVE_COLOR };
                let _ = icon.set_icon(square_icon(color));
            }
        }
        self.shown = state;
    }
}

#[cfg(windows)]
const NO_GOALS: &str = "No goals set";
#[cfg(windows)]
const STOP_FOCUS_IDLE: &str = "Stop focus session";
#[cfg(windows)]
const PAUSE: &str = "Pause tracking";
#[cfg(windows)]
const ACTIVE_COLOR: [u8; 4] = [41, 128, 185, 255];
#[cfg(windows)]
const PAUSED_COLOR: [u8; 4] = [140, 140, 140, 255];

#[cfg(windows)]
thread_local! {
    static TRAY: RefCell<Option<TrayMenu>> = const { RefCell::new(None) };
}

#[cfg(windows)]
unsafe extern "system" fn timer_callback(
    _hwnd: windows_sys::Win32::Foundation::HWND,
    _msg: u32,
    _id: usize,
    _time: u32,
) {
    TRAY.with(|t| {
        // An open menu runs its own message loop, so this can be called while borrowed.
        if let Ok(mut tray) = t.try_borrow_mut() {
            if let Some(tray) = tray.as_mut() {
                tray.refresh();
            }
        }
    });
}

#[cfg(windows)]
fn square_icon(color: [u8; 4]) -> Option<Icon> {
    const SIZE: u32 = 16;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let inside = (2..14).contains(&x) && (2..14).contains(&y);
            rgba.extend_from_slice(if inside { &color } else { &[0, 0, 0, 0] });
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_actions() {
        assert_eq!(parse_action("open_ui"), Some(TrayAction::OpenUi));
        assert_eq!(parse_action("focus_45"), Some(TrayAction::StartFocus(45)));
        assert_eq!(parse_action("focus_x"), None);
        assert_eq!(parse_action("total_time"), None);
    }

    #[test]
    fn updater_shares_state_with_the_tray() {
        let tray = TrayManager::new(|_| {});
        assert_eq!(tray.updater().state().total, "Today: --");
        tray.updater().update(|s| s.paused = true);
        assert_eq!(tray.updater().state().tooltip(), "Tally: tracking paused");
    }
}
