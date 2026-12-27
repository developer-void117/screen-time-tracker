//! What the dashboard can ask for.

use std::collections::BTreeMap;

use chrono::{DateTime, Days, Local, NaiveDate};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_updater::UpdaterExt;

use crate::Shared;
use crate::breaks::BREAK_SECS;
use crate::days::{by_hour_of_day, day_edges, day_start, hour_edges};
use crate::store::{
    AppUsage, Bucket, FocusResult, FocusTarget, Segment, SessionRow, Store, StoreError, longest,
};

type Reply<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Usage in a range: per app, per category, and over time.
#[derive(Debug, Serialize)]
pub struct Summary {
    /// First day shown, `YYYY-MM-DD`.
    from: NaiveDate,
    /// Last day shown.
    to: NaiveDate,
    total: i64,
    apps: Vec<AppUsage>,
    /// Time apps were open behind another one. Not part of `total`.
    background: Vec<AppUsage>,
    by_category: BTreeMap<String, i64>,
    buckets: Vec<Bucket>,
    /// Most time in one go, without a break.
    longest_stretch: i64,
    /// Total of the day before, for today only up to the same time of day. `None` when
    /// nothing was recorded that day, or when this is not a single day.
    day_before: Option<i64>,
    /// Which app was in front when; empty when this is not a single day.
    timeline: Vec<Segment>,
}

fn summary(
    store: &Store,
    from: NaiveDate,
    to: NaiveDate,
    edges: &[i64],
) -> Result<Summary, StoreError> {
    let apps = store.usage_by_app(edges[0], edges[edges.len() - 1])?;
    let mut by_category = BTreeMap::new();
    for app in &apps {
        *by_category.entry(app.category.clone()).or_insert(0) += app.seconds;
    }
    let total = apps.iter().map(|a| a.seconds).sum();
    let background = store.background_by_app(&from.to_string(), &to.to_string())?;
    Ok(Summary {
        from,
        to,
        total,
        apps,
        background,
        by_category,
        buckets: store.buckets(edges)?,
        longest_stretch: store.longest_stretch(edges[0], edges[edges.len() - 1], BREAK_SECS)?,
        day_before: None,
        timeline: Vec::new(),
    })
}

/// Total of the day `start..end`, but only its first `elapsed` seconds; `None` when the whole
/// day is empty.
fn total_so_far(
    store: &Store,
    start: i64,
    end: i64,
    elapsed: i64,
) -> Result<Option<i64>, StoreError> {
    let total = |to| -> Result<i64, StoreError> {
        Ok(store.usage_by_app(start, to)?.iter().map(|a| a.seconds).sum())
    };
    if total(end)? == 0 {
        return Ok(None);
    }
    total(end.min(start + elapsed)).map(Some)
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// One day by hour; today when no date is given.
#[tauri::command]
pub fn day_summary(shared: State<Shared>, date: Option<NaiveDate>) -> Reply<Summary> {
    let date = date.unwrap_or_else(today);
    let store = &shared.engine().store;
    let mut day = summary(store, date, date, &hour_edges(&Local, date)).map_err(text)?;
    let start = day_start(&Local, date);
    let elapsed = if date == today() { Local::now().timestamp() - start } else { i64::MAX / 2 };
    let before = day_start(&Local, date - Days::new(1));
    day.day_before = total_so_far(store, before, start, elapsed).map_err(text)?;
    day.timeline = store.timeline(start, day_start(&Local, date + Days::new(1))).map_err(text)?;
    Ok(day)
}

/// Seven days by day, ending on `end_date` (today when not given).
#[tauri::command]
pub fn week_summary(shared: State<Shared>, end_date: Option<NaiveDate>) -> Reply<Summary> {
    let to = end_date.unwrap_or_else(today);
    let from = to - Days::new(6);
    summary(&shared.engine().store, from, to, &day_edges(&Local, from, 7)).map_err(text)
}

/// Every known app with its time over the last 7 days.
#[tauri::command]
pub fn apps(shared: State<Shared>) -> Reply<Vec<AppUsage>> {
    let edges = day_edges(&Local, today() - Days::new(6), 7);
    shared.engine().store.all_apps(edges[0], edges[7]).map_err(text)
}

/// Days shown on an app's own page.
const APP_DAYS: u64 = 30;

/// One app over the last `APP_DAYS` days.
#[derive(Debug, Serialize)]
pub struct AppDetails {
    app: AppUsage,
    /// First day of `days`.
    from: NaiveDate,
    /// Seconds on each day, the last one today.
    days: Vec<i64>,
    /// Seconds in each hour of the day, all days together.
    hours: [i64; 24],
    longest_session: i64,
}

#[tauri::command]
pub fn app_details(shared: State<Shared>, app_id: i64) -> Reply<AppDetails> {
    let from = today() - Days::new(APP_DAYS - 1);
    let edges = day_edges(&Local, from, APP_DAYS);
    let (first, last) = (edges[0], edges[edges.len() - 1]);
    let store = &shared.engine().store;
    let app = store.all_apps(first, last).map_err(text)?;
    let app = app.into_iter().find(|a| a.app_id == app_id).ok_or("this app is not known")?;
    let spans = store.app_spans(app_id, first, last).map_err(text)?;
    let on = |day: &[i64]| spans.iter().map(|s| (s.1.min(day[1]) - s.0.max(day[0])).max(0)).sum();
    Ok(AppDetails {
        app,
        from,
        days: edges.windows(2).map(on).collect(),
        hours: by_hour_of_day(&Local, &spans),
        longest_session: longest(&spans, BREAK_SECS),
    })
}

#[tauri::command]
pub fn set_app_hidden(shared: State<Shared>, app_id: i64, hidden: bool) -> Reply<()> {
    shared.engine().store.set_hidden(app_id, hidden).map_err(text)
}

/// An app's icon as raw RGBA pixels (`ICON_SIZE` squared), or nothing if it has none.
/// Async, so reading the file never holds up the window.
#[tauri::command(async)]
pub fn app_icon(shared: State<Shared>, app_id: i64) -> Reply<tauri::ipc::Response> {
    let path = shared.engine().store.app_path(app_id).map_err(text)?;
    let icon = path.and_then(|p| crate::platform::file_icon(&p));
    Ok(tauri::ipc::Response::new(icon.unwrap_or_default()))
}

#[tauri::command]
pub fn set_app_category(shared: State<Shared>, app_id: i64, category: String) -> Reply<()> {
    shared.engine().set_category(app_id, &category).map_err(text)
}

#[tauri::command]
pub fn set_app_limit(shared: State<Shared>, app_id: i64, minutes: Option<i64>) -> Reply<()> {
    shared.engine().store.set_app_limit(app_id, minutes).map_err(text)
}

#[tauri::command]
pub fn category_limits(shared: State<Shared>) -> Reply<BTreeMap<String, i64>> {
    shared.engine().store.category_limits().map_err(text)
}

#[tauri::command]
pub fn set_category_limit(
    shared: State<Shared>,
    category: String,
    minutes: Option<i64>,
) -> Reply<()> {
    shared.engine().store.set_category_limit(&category, minutes).map_err(text)
}

#[derive(Debug, Serialize)]
pub struct Settings {
    idle_minutes: u64,
    /// 0 is off.
    break_minutes: i64,
    weekly_summary: bool,
    /// "system", "light" or "dark".
    theme: String,
    paused: bool,
    autostart: bool,
    version: String,
}

#[tauri::command]
pub fn get_settings(app: AppHandle, shared: State<Shared>) -> Reply<Settings> {
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    let version = app.package_info().version.to_string();
    let engine = shared.engine();
    Ok(Settings {
        idle_minutes: engine.idle_minutes(),
        break_minutes: engine.break_minutes(),
        weekly_summary: engine.weekly_summary().map_err(text)?,
        theme: engine.store.setting("theme").map_err(text)?.unwrap_or("system".into()),
        paused: engine.paused(),
        autostart,
        version,
    })
}

#[tauri::command]
pub fn set_idle_minutes(shared: State<Shared>, minutes: u64) -> Reply<()> {
    if !(1..=60).contains(&minutes) {
        return Err("choose between 1 and 60 minutes".into());
    }
    shared.engine().set_idle_minutes(minutes).map_err(text)
}

/// Minutes of use before a break reminder; 0 turns it off.
#[tauri::command]
pub fn set_break_minutes(shared: State<Shared>, minutes: i64) -> Reply<()> {
    if minutes != 0 && !(15..=480).contains(&minutes) {
        return Err("choose between 15 minutes and 8 hours".into());
    }
    shared.engine().set_break_minutes(minutes).map_err(text)
}

#[tauri::command]
pub fn set_weekly_summary(shared: State<Shared>, enabled: bool) -> Reply<()> {
    shared.engine().set_weekly_summary(enabled).map_err(text)
}

/// Light, dark or the same as Windows, for the page and the title bar.
#[tauri::command]
pub fn set_theme(window: WebviewWindow, shared: State<Shared>, theme: String) -> Reply<()> {
    if !["system", "light", "dark"].contains(&theme.as_str()) {
        return Err(format!("unknown theme: {theme}"));
    }
    shared.engine().store.set_setting("theme", &theme).map_err(text)?;
    window.set_theme(crate::theme(&theme)).map_err(text)?;
    crate::colour_title_bar(&window.as_ref().window());
    Ok(())
}

#[tauri::command]
pub fn set_paused(app: AppHandle, paused: bool) {
    crate::set_paused(&app, paused);
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Reply<()> {
    let autostart = app.autolaunch();
    if enabled { autostart.enable() } else { autostart.disable() }.map_err(text)
}

#[derive(Debug, Serialize)]
pub struct Status {
    tracking: bool,
    app_id: Option<i64>,
    app: Option<String>,
    category: Option<String>,
    since: Option<i64>,
    /// Seconds the current app was used today, this time included.
    today: i64,
    /// Why time is not being saved right now, if something is wrong.
    error: Option<String>,
}

#[tauri::command]
pub fn status(shared: State<Shared>) -> Status {
    let engine = shared.engine();
    let now = engine.now();
    let edges = day_edges(&Local, today(), 1);
    let app_id = now.as_ref().map(|n| n.app_id);
    let spans = app_id.and_then(|id| engine.store.app_spans(id, edges[0], edges[1]).ok());
    Status {
        app_id,
        today: spans.unwrap_or_default().iter().map(|s| s.1 - s.0).sum(),
        tracking: !engine.paused(),
        since: now.as_ref().map(|n| n.since),
        category: now.as_ref().map(|n| n.category.clone()),
        app: now.map(|n| n.app),
        error: engine.last_error().map(str::to_string),
    }
}

/// Save the sessions of `from..=to` (local days) as CSV; returns how many rows.
#[tauri::command]
pub fn export_csv(
    shared: State<Shared>,
    path: String,
    from: NaiveDate,
    to: NaiveDate,
) -> Reply<usize> {
    if to < from {
        return Err("the first day must come before the last day".into());
    }
    let start = day_edges(&Local, from, 0)[0];
    let end = day_edges(&Local, to, 1)[1];
    let rows = shared.engine().store.sessions(start, end).map_err(text)?;
    std::fs::write(path, csv(&rows)).map_err(text)?;
    Ok(rows.len())
}

/// Focus sessions shown on their page.
const FOCUS_SHOWN: i64 = 20;

/// The last focus sessions, newest first; the first may still be running.
#[tauri::command]
pub fn focus_sessions(shared: State<Shared>) -> Reply<Vec<FocusResult>> {
    let store = &shared.engine().store;
    let rows = store.focus_rows(FOCUS_SHOWN).map_err(text)?;
    rows.into_iter().map(|f| store.focus_result(f).map_err(text)).collect()
}

#[tauri::command]
pub fn start_focus(shared: State<Shared>, minutes: i64, target: FocusTarget) -> Reply<()> {
    shared.engine().start_focus(Local::now().timestamp(), minutes, &target).map_err(text)
}

#[tauri::command]
pub fn stop_focus(shared: State<Shared>) -> Reply<()> {
    shared.engine().stop_focus(Local::now().timestamp()).map_err(text)
}

#[tauri::command]
pub fn clear_history(shared: State<Shared>) -> Reply<()> {
    shared.engine().clear_history().map_err(text)
}

/// The newer version on GitHub, if there is one. Only runs when the user asks: this and
/// `install_update` are the app's only use of the internet.
#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Reply<Option<String>> {
    let update = app.updater().map_err(text)?.check().await.map_err(text)?;
    Ok(update.map(|u| u.version))
}

/// Download the newer version, check its signature, install it and restart.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Reply<()> {
    let update = app.updater().map_err(text)?.check().await.map_err(text)?;
    let update = update.ok_or("there is no newer version")?;
    let setup = update.download(|_, _| {}, || {}).await.map_err(text)?;
    // The installer ends this process, so save the open session first.
    app.state::<Shared>().engine().close();
    update.install(setup).map_err(text)
}

fn csv(rows: &[SessionRow]) -> String {
    // The byte order mark makes Excel read names with accents correctly.
    let mut out = String::from("\u{feff}app,exe,category,start,end,seconds\r\n");
    for r in rows {
        let fields = [
            field(&r.app),
            field(&r.exe),
            field(&r.category),
            local_time(r.start),
            local_time(r.end),
            (r.end - r.start).to_string(),
        ];
        out.push_str(&fields.join(","));
        out.push_str("\r\n");
    }
    out
}

fn local_time(at: i64) -> String {
    let at = DateTime::from_timestamp(at, 0).unwrap_or_default();
    at.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S").to_string()
}

fn field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_awkward_names() {
        let row = SessionRow {
            app: "Say \"hi\", app".into(),
            exe: "hi.exe".into(),
            category: "Other".into(),
            start: 1_000_000,
            end: 1_000_060,
        };
        let text = csv(&[row]);
        let line = text.lines().nth(1).unwrap();
        assert!(line.starts_with("\"Say \"\"hi\"\", app\",hi.exe,Other,"));
        assert!(line.ends_with(",60"));
    }

    #[test]
    fn the_day_before_counts_up_to_the_same_time() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(total_so_far(&store, 0, 1000, 500).unwrap(), None);
        let id = store.add_app("a.exe", "a.exe", "a.exe", "A", 0).unwrap();
        let session = store.start_session(id, 400).unwrap();
        store.set_session_end(session, 700).unwrap();
        assert_eq!(total_so_far(&store, 0, 1000, 100).unwrap(), Some(0));
        assert_eq!(total_so_far(&store, 0, 1000, 500).unwrap(), Some(100));
        assert_eq!(total_so_far(&store, 0, 1000, i64::MAX / 2).unwrap(), Some(300));
    }

    #[test]
    fn summary_totals_add_up() {
        let store = Store::open_in_memory().unwrap();
        for (exe, start, end) in [("chrome.exe", 10, 50), ("code.exe", 50, 70)] {
            let id = store.add_app(exe, exe, exe, exe, 0).unwrap();
            let session = store.start_session(id, start).unwrap();
            store.set_session_end(session, end).unwrap();
        }
        let day = NaiveDate::default();
        let s = summary(&store, day, day, &[0, 30, 100]).unwrap();
        assert_eq!(s.total, 60);
        assert_eq!(s.by_category["Browsing"], 40);
        let bucketed: i64 = s.buckets.iter().flat_map(|b| b.by_category.values()).sum();
        assert_eq!(bucketed, s.total);
    }
}
