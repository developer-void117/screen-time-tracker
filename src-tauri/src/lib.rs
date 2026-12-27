//! Screen Time Tracker: records which app is in front, locally and passively.

pub mod breaks;
pub mod categories;
mod commands;
pub mod days;
pub mod platform;
pub mod sessionizer;
pub mod store;
pub mod tracker;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chrono::{Days, Local, NaiveDate, Utc};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, Theme, WebviewWindowBuilder, Window, WindowEvent, Wry};
use tauri_plugin_notification::NotificationExt;

use store::Store;
use tracker::Engine;

/// Passed by "start with Windows": start in the tray without opening the window.
const MINIMIZED: &str = "--minimized";

/// State shared by the tracking thread, the tray and the dashboard.
#[derive(Clone)]
pub(crate) struct Shared(Arc<Mutex<Engine>>);

impl Shared {
    /// The engine. A panic elsewhere must not stop tracking, so a poisoned lock is reused.
    pub(crate) fn engine(&self) -> MutexGuard<'_, Engine> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The tray's "Pause / Resume" entry, whose text follows the state.
struct PauseItem(MenuItem<Wry>);

/// Pause or resume, from the tray or the dashboard.
pub(crate) fn set_paused(app: &AppHandle, paused: bool) {
    app.state::<Shared>().engine().set_paused(paused);
    let _ = app.state::<PauseItem>().0.set_text(if paused {
        "Resume tracking"
    } else {
        "Pause tracking"
    });
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(if paused {
            "Screen Time Tracker (paused)"
        } else {
            "Screen Time Tracker"
        }));
    }
}

/// The look chosen in Settings; `None` follows Windows.
pub(crate) fn theme(name: &str) -> Option<Theme> {
    match name {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    }
}

/// Give our own title bar the colour of the side menu (`--side` in App.css).
pub(crate) fn colour_title_bar(window: &Window) {
    let dark = window.theme().is_ok_and(|t| t == Theme::Dark);
    let (bar, ink) = if dark { (0x0f1e21, 0xedf5f2) } else { (0xffffff, 0x10262a) };
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        platform::colour_title_bar(hwnd.0, bar, ink);
    }
    #[cfg(not(windows))]
    let _ = (bar, ink);
}

/// Bring the dashboard to the front. It only exists while open: the web engine behind it
/// needs far more memory than the tracker itself.
fn show_window(app: &AppHandle) {
    let app = app.clone();
    // Creating a window inside an event handler can deadlock on Windows, a thread cannot.
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
            return;
        }
        let config = &app.config().app.windows[0];
        let look = app.state::<Shared>().engine().store.setting("theme");
        let look = theme(&look.ok().flatten().unwrap_or_default());
        let window = WebviewWindowBuilder::from_config(&app, config)
            .and_then(|window| window.theme(look).build());
        match window {
            Ok(window) => {
                colour_title_bar(&window.as_ref().window());
                let _ = window.set_focus();
            }
            Err(e) => notify(&app, "Could not open the dashboard", &e.to_string()),
        }
    });
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

/// One look per second, limits, background time and the weekly summary every minute, and old
/// history deleted once a day.
fn spawn_tracker(app: AppHandle, shared: Shared) {
    platform::watch_screen();
    std::thread::spawn(move || {
        let mut input = platform::Input::new();
        let mut watcher = platform::Watcher::default();
        let mut player = platform::Player::default();
        let mut last_check = Instant::now();
        let mut cleaned_on = None;
        loop {
            let today = Local::now().date_naive();
            if cleaned_on != Some(today) {
                let first = days::first_day_kept(today);
                let store = &shared.engine().store;
                if store.delete_before(days::day_start(&Local, first)).is_ok()
                    && store.delete_background_before(&first.to_string()).is_ok()
                {
                    cleaned_on = Some(today);
                }
            }
            if !shared.engine().paused() {
                let mut seen = watcher.foreground();
                let idle = input.idle_secs();
                if let Some(seen) = &mut seen {
                    seen.playing = player.playing(&seen.exe, idle);
                }
                let now = Utc::now().timestamp();
                let reminder = {
                    let mut engine = shared.engine();
                    let screen_on = platform::screen_on();
                    engine.tick(now, seen.as_ref(), idle, screen_on, platform::file_description);
                    engine.break_reminder(now, seen.as_ref(), idle)
                };
                if let Some(text) = reminder {
                    notify(&app, "Time for a break?", &text);
                }
            }
            // Also while paused, so a running focus session always says when it is over.
            let focus = shared.engine().focus_done(Utc::now().timestamp());
            if let Ok(Some(text)) = focus {
                notify(&app, "Focus session done", &text);
            }
            if last_check.elapsed() >= Duration::from_secs(60) {
                last_check = Instant::now();
                every_minute(&app, &shared, today);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

fn every_minute(app: &AppHandle, shared: &Shared, today: NaiveDate) {
    let day = today.to_string();
    let due = shared.engine().background_due();
    if due {
        let running = platform::running_exes();
        let _ = shared.engine().add_background(&day, &running);
    }
    let in_use = shared.engine().in_use();
    if in_use {
        let monday = days::monday(today);
        let start = |weeks_ago: u64| days::day_start(&Local, monday - Days::new(7 * weeks_ago));
        let summary =
            shared.engine().new_weekly_summary(&monday.to_string(), [start(2), start(1), start(0)]);
        if let Ok(Some(text)) = summary {
            notify(app, "Your screen time last week", &text);
        }
    }
    let edges = days::day_edges(&Local, today, 1);
    let alerts = shared.engine().new_limit_alerts(&day, edges[0], edges[1]);
    for text in alerts.unwrap_or_default() {
        notify(app, "Daily limit reached", &text);
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open dashboard", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause tracking", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &pause, &quit])?;
    app.manage(PauseItem(pause));

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Screen Time Tracker")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "pause" => {
                let paused = app.state::<Shared>().engine().paused();
                set_paused(app, !paused);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Closing the window keeps tracking in the tray; say so the first time.
fn tray_hint(app: &AppHandle) {
    let first_time = {
        let shared = app.state::<Shared>();
        let engine = shared.engine();
        let shown = matches!(engine.store.setting("tray_hint_shown"), Ok(Some(_)));
        !shown && engine.store.set_setting("tray_hint_shown", "1").is_ok()
    };
    if first_time {
        notify(
            app,
            "Still tracking",
            "Screen Time Tracker keeps running next to the clock. Right-click its icon to pause or quit.",
        );
    }
}

/// Start the app.
pub fn run() {
    tauri::Builder::default()
        // First, so a second launch ends before it opens the database or tracks anything.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_window(app)))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let store = Store::open(&dir.join("tracker.sqlite3"))?;
            let shared = Shared(Arc::new(Mutex::new(Engine::new(store)?)));
            app.manage(shared.clone());
            build_tray(app.handle())?;
            spawn_tracker(app.handle().clone(), shared);
            if !std::env::args().any(|a| a == MINIMIZED) {
                show_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { .. } => tray_hint(window.app_handle()),
            WindowEvent::ThemeChanged(_) => colour_title_bar(window),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::day_summary,
            commands::week_summary,
            commands::apps,
            commands::app_details,
            commands::app_icon,
            commands::set_app_hidden,
            commands::set_app_category,
            commands::set_app_limit,
            commands::category_limits,
            commands::set_category_limit,
            commands::get_settings,
            commands::set_idle_minutes,
            commands::set_break_minutes,
            commands::set_weekly_summary,
            commands::set_theme,
            commands::set_paused,
            commands::set_autostart,
            commands::status,
            commands::export_csv,
            commands::focus_sessions,
            commands::start_focus,
            commands::stop_focus,
            commands::clear_history,
            commands::check_for_update,
            commands::install_update,
        ])
        .build(tauri::generate_context!())
        .expect("could not start Screen Time Tracker")
        .run(|app, event| match event {
            // No code: the last window closed. Only Quit in the tray ends the app.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            RunEvent::Exit => app.state::<Shared>().engine().close(),
            _ => {}
        });
}
