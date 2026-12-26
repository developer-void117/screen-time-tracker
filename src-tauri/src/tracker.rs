//! The engine behind the app: takes one look per second, keeps the open session in the
//! database up to date and says which daily limits were just reached.
//!
//! `Engine` never reads the clock or Windows itself, so tests drive it with made-up times.

use std::collections::BTreeSet;

use crate::categories::{app_key, display_name};
use crate::platform::Foreground;
use crate::sessionizer::{Event, Observation, Sessionizer};
use crate::store::{Result, Store};

/// Default minutes without input before the user counts as away.
pub const DEFAULT_IDLE_MINUTES: u64 = 5;
/// The open session's end is written at most this often (seconds).
const WRITE_EVERY: i64 = 5;

/// The session being recorded.
#[derive(Debug, Clone)]
struct Current {
    session_id: i64,
    app_id: i64,
    name: String,
    category: String,
    start: i64,
    written: i64,
}

/// What is being tracked right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Now {
    pub app: String,
    pub category: String,
    pub since: i64,
}

/// Tracking state plus the database. Lives in one mutex, so pausing, quitting and clearing
/// can never race with a tick.
pub struct Engine {
    pub store: Store,
    sessionizer: Sessionizer,
    current: Option<Current>,
    paused: bool,
    last_error: Option<String>,
}

impl Engine {
    pub fn new(store: Store) -> Result<Self> {
        let minutes = store
            .setting("idle_minutes")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_IDLE_MINUTES);
        Ok(Self {
            store,
            sessionizer: Sessionizer::new(minutes * 60),
            current: None,
            paused: false,
            last_error: None,
        })
    }

    pub fn idle_minutes(&self) -> u64 {
        self.sessionizer.idle_limit_secs / 60
    }

    /// Change how long without input counts as away. The caller checks the range.
    pub fn set_idle_minutes(&mut self, minutes: u64) -> Result<()> {
        self.store.set_setting("idle_minutes", &minutes.to_string())?;
        self.sessionizer.idle_limit_secs = minutes * 60;
        Ok(())
    }

    /// Change an app's category, also for the session being recorded.
    pub fn set_category(&mut self, app_id: i64, category: &str) -> Result<()> {
        self.store.set_category(app_id, category)?;
        if let Some(c) = self.current.as_mut().filter(|c| c.app_id == app_id) {
            c.category = category.to_string();
        }
        Ok(())
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Pause (closing the open session) or resume.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.close();
        }
    }

    pub fn now(&self) -> Option<Now> {
        self.current.as_ref().map(|c| Now {
            app: c.name.clone(),
            category: c.category.clone(),
            since: c.start,
        })
    }

    /// Why the last tick could not be saved, if it could not.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Record one look at the PC. `describe` gives a program's display name from its path.
    pub fn tick(
        &mut self,
        now: i64,
        seen: Option<&Foreground>,
        idle_secs: u64,
        describe: impl Fn(&str) -> Option<String>,
    ) {
        if self.paused {
            return;
        }
        let observation = Observation {
            app: seen.map(|f| app_key(&f.path)),
            idle_secs,
            fullscreen: seen.is_some_and(|f| f.fullscreen),
        };
        let events = self.sessionizer.observe(now, &observation);
        match self.apply(events, seen, &describe) {
            Ok(()) => self.last_error = None,
            Err(e) => {
                // Forget the open session so the next tick starts over instead of being lost.
                self.sessionizer.close();
                self.current = None;
                self.last_error = Some(e.to_string());
            }
        }
    }

    /// End the open session (pause, quit).
    pub fn close(&mut self) {
        let events = self.sessionizer.close();
        if let Err(e) = self.apply(events, None, &|_| None) {
            self.last_error = Some(e.to_string());
        }
        self.current = None;
    }

    /// Delete all history. The app in front starts a fresh session on the next tick.
    pub fn clear_history(&mut self) -> Result<()> {
        self.close();
        self.store.clear_history()
    }

    fn apply(
        &mut self,
        events: Vec<Event>,
        seen: Option<&Foreground>,
        describe: &dyn Fn(&str) -> Option<String>,
    ) -> Result<()> {
        for event in events {
            match event {
                Event::Start { app, at } => {
                    let Some(seen) = seen else { continue };
                    let name = || display_name(describe(&seen.path), &seen.exe);
                    match self.store.app_id(&app)? {
                        None => {
                            self.store.add_app(&app, &seen.path, &seen.exe, &name(), at)?;
                        }
                        Some(id) if self.store.app_path(id)?.as_deref() != Some(&seen.path) => {
                            self.store.set_app_path(id, &seen.path, &name())?;
                        }
                        Some(_) => {}
                    }
                    let (id, name, category) = self.store.app_info(&app)?;
                    let session_id = self.store.start_session(id, at)?;
                    self.current = Some(Current {
                        session_id,
                        app_id: id,
                        name,
                        category,
                        start: at,
                        written: at,
                    });
                }
                Event::Extend { at } => {
                    if let Some(c) = &mut self.current
                        && at - c.written >= WRITE_EVERY
                    {
                        self.store.set_session_end(c.session_id, at)?;
                        c.written = at;
                    }
                }
                Event::End { at } => {
                    if let Some(c) = self.current.take() {
                        self.store.set_session_end(c.session_id, at)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Limits reached in the day `[from, to)` that were not announced yet, as messages.
    /// Each limit is returned once per day, also across restarts; a changed limit counts anew.
    pub fn new_limit_alerts(&self, day: &str, from: i64, to: i64) -> Result<Vec<String>> {
        let stored = self.store.setting("notified")?.unwrap_or_default();
        let mut lines = stored.lines();
        let mut done: BTreeSet<String> = if lines.next() == Some(day) {
            lines.map(str::to_string).collect()
        } else {
            BTreeSet::new()
        };

        let usage = self.store.usage_by_app(from, to)?;
        let mut reached = Vec::new();
        for app in &usage {
            if let Some(limit) = app.limit_minutes.filter(|m| app.seconds >= m * 60) {
                reached.push((format!("app:{}:{limit}", app.app_id), app.name.clone(), limit));
            }
        }
        for (category, limit) in self.store.category_limits()? {
            let seconds: i64 =
                usage.iter().filter(|a| a.category == category).map(|a| a.seconds).sum();
            if seconds >= limit * 60 {
                reached.push((format!("category:{category}:{limit}"), category, limit));
            }
        }

        let mut alerts = Vec::new();
        for (id, name, limit) in reached {
            if done.insert(id) {
                alerts
                    .push(format!("{name}: you reached today's limit of {}.", minutes_text(limit)));
            }
        }
        if !alerts.is_empty() {
            let ids: Vec<_> = done.into_iter().collect();
            self.store.set_setting("notified", &format!("{day}\n{}", ids.join("\n")))?;
        }
        Ok(alerts)
    }
}

fn minutes_text(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new(Store::open_in_memory().unwrap()).unwrap()
    }

    fn app(path: &str) -> Foreground {
        Foreground {
            path: path.into(),
            exe: crate::platform::file_name(path).into(),
            fullscreen: false,
        }
    }

    fn run(e: &mut Engine, app: &Foreground, from: i64, to: i64) {
        for t in from..=to {
            e.tick(t, Some(app), 0, |_| None);
        }
    }

    fn seconds(e: &Engine) -> Vec<(String, i64)> {
        let usage = e.store.usage_by_app(0, i64::MAX).unwrap();
        usage.into_iter().map(|u| (u.name, u.seconds)).collect()
    }

    #[test]
    fn records_apps_with_their_display_name() {
        let mut e = engine();
        let chrome = app("C:\\chrome.exe");
        e.tick(100, Some(&chrome), 0, |_| Some("Google Chrome".into()));
        assert_eq!(e.now().unwrap().app, "Google Chrome");
        assert_eq!(e.now().unwrap().category, "Browsing");
        run(&mut e, &chrome, 101, 130);
        run(&mut e, &app("C:\\code.exe"), 131, 141);
        e.close();
        assert_eq!(seconds(&e), [("Google Chrome".into(), 31), ("Code".into(), 10)]);
    }

    #[test]
    fn a_running_session_is_saved_every_few_seconds() {
        let mut e = engine();
        run(&mut e, &app("C:\\a.exe"), 0, 4);
        assert!(seconds(&e).is_empty());
        run(&mut e, &app("C:\\a.exe"), 5, 9);
        assert_eq!(seconds(&e), [("A".into(), 5)]);
    }

    #[test]
    fn pausing_stops_the_clock_and_resuming_starts_a_new_session() {
        let mut e = engine();
        let a = app("C:\\a.exe");
        run(&mut e, &a, 0, 20);
        e.set_paused(true);
        assert_eq!(e.now(), None);
        run(&mut e, &a, 21, 50);
        assert_eq!(seconds(&e), [("A".into(), 20)]);
        e.set_paused(false);
        run(&mut e, &a, 51, 61);
        e.close();
        assert_eq!(seconds(&e), [("A".into(), 30)]);
    }

    #[test]
    fn clearing_history_keeps_tracking_the_same_app() {
        let mut e = engine();
        let a = app("C:\\a.exe");
        run(&mut e, &a, 0, 100);
        e.clear_history().unwrap();
        assert!(seconds(&e).is_empty());
        run(&mut e, &a, 101, 111);
        e.close();
        assert_eq!(seconds(&e), [("A".into(), 10)]);
    }

    #[test]
    fn an_app_update_in_a_new_folder_is_still_the_same_app() {
        let mut e = engine();
        run(&mut e, &app("C:\\Discord\\app-1.0.9001\\Discord.exe"), 0, 10);
        e.close();
        run(&mut e, &app("C:\\Discord\\app-1.0.9002\\Discord.exe"), 20, 30);
        e.close();
        assert_eq!(seconds(&e), [("Discord".into(), 20)]);
        // The newest folder is where its icon is.
        let path = e.store.app_path(1).unwrap().unwrap();
        assert!(path.contains("9002"));
    }

    #[test]
    fn idle_setting_is_remembered() {
        let mut e = engine();
        assert_eq!(e.idle_minutes(), 5);
        e.set_idle_minutes(2).unwrap();
        let again = Engine::new(e.store).unwrap();
        assert_eq!(again.idle_minutes(), 2);
    }

    #[test]
    fn a_save_error_is_reported_and_tracking_recovers() {
        let mut e = engine();
        let a = app("C:\\a.exe");
        e.store.set_read_only(true);
        run(&mut e, &a, 0, 3);
        assert!(e.last_error().is_some());
        e.store.set_read_only(false);
        run(&mut e, &a, 4, 14);
        assert_eq!(e.last_error(), None);
        e.close();
        assert_eq!(seconds(&e), [("A".into(), 10)]);
    }

    #[test]
    fn each_limit_alerts_once_a_day() {
        let mut e = engine();
        run(&mut e, &app("C:\\steamapps\\common\\g\\g.exe"), 0, 90);
        let id = e.store.usage_by_app(0, 1000).unwrap()[0].app_id;
        assert!(e.new_limit_alerts("d1", 0, 1000).unwrap().is_empty());
        e.store.set_app_limit(id, Some(1)).unwrap();
        e.store.set_category_limit("Games", Some(1)).unwrap();
        let alerts = e.new_limit_alerts("d1", 0, 1000).unwrap();
        assert_eq!(
            alerts,
            [
                "G: you reached today's limit of 1 min.",
                "Games: you reached today's limit of 1 min."
            ]
        );
        assert!(e.new_limit_alerts("d1", 0, 1000).unwrap().is_empty());
        assert_eq!(e.new_limit_alerts("d2", 0, 1000).unwrap().len(), 2);
        // Not reached: nothing.
        e.store.set_app_limit(id, Some(2)).unwrap();
        e.store.set_category_limit("Games", None).unwrap();
        assert!(e.new_limit_alerts("d3", 0, 1000).unwrap().is_empty());
        assert_eq!(minutes_text(90), "1 h 30 min");
    }
}
