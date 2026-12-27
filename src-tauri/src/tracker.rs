//! The engine behind the app: takes one look per second, keeps the open session in the
//! database up to date and says which daily limits were just reached.
//!
//! `Engine` never reads the clock or Windows itself, so tests drive it with made-up times.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::breaks::BreakTimer;
use crate::categories::{IDLE_CATEGORY, OWN_EXE, app_key, display_name};
use crate::platform::{Foreground, file_name, is_shell_exe};
use crate::sessionizer::{Event, IDLE, Observation, Sessionizer};
use crate::store::{FocusTarget, Result, Store, StoreError};

/// Default minutes without input before the user counts as away.
pub const DEFAULT_IDLE_MINUTES: u64 = 5;
/// Default minutes of use before a break reminder.
const DEFAULT_BREAK_MINUTES: i64 = 120;
/// Always running or not really open, so their background time would mean nothing.
const NEVER_BACKGROUND: [&str; 4] =
    ["explorer.exe", "systemsettings.exe", "applicationframehost.exe", OWN_EXE];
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
    pub app_id: i64,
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
    breaks: BreakTimer,
    break_minutes: i64,
    /// Seconds each app, or idle time, was counted since background time was last added.
    in_front: HashMap<i64, i64>,
    last_tick: Option<i64>,
    /// The newest focus session and its end, until its message was given.
    focus: Option<(i64, i64)>,
}

impl Engine {
    pub fn new(store: Store) -> Result<Self> {
        let minutes = store
            .setting("idle_minutes")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_IDLE_MINUTES);
        let break_minutes = store
            .setting("break_minutes")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_BREAK_MINUTES);
        let focus = store.focus_rows(1)?.first().map(|f| (f.id, f.end));
        Ok(Self {
            focus,
            breaks: BreakTimer::default(),
            break_minutes,
            store,
            sessionizer: Sessionizer::new(minutes * 60),
            current: None,
            paused: false,
            last_error: None,
            in_front: HashMap::new(),
            last_tick: None,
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

    /// Minutes of use before a break reminder; 0 is off.
    pub fn break_minutes(&self) -> i64 {
        self.break_minutes
    }

    pub fn set_break_minutes(&mut self, minutes: i64) -> Result<()> {
        self.store.set_setting("break_minutes", &minutes.to_string())?;
        self.break_minutes = minutes;
        Ok(())
    }

    /// Whether the weekly summary is wanted.
    pub fn weekly_summary(&self) -> Result<bool> {
        Ok(self.store.setting("weekly_summary")?.as_deref() != Some("0"))
    }

    pub fn set_weekly_summary(&self, on: bool) -> Result<()> {
        self.store.set_setting("weekly_summary", if on { "1" } else { "0" })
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
        self.last_tick = None;
        if paused {
            self.close();
        }
    }

    pub fn now(&self) -> Option<Now> {
        self.current.as_ref().map(|c| Now {
            app_id: c.app_id,
            app: c.name.clone(),
            category: c.category.clone(),
            since: c.start,
        })
    }

    /// Whether an app is being used, and the time is not just idle.
    pub fn in_use(&self) -> bool {
        self.current.as_ref().is_some_and(|c| c.category != IDLE_CATEGORY)
    }

    /// Why the last tick could not be saved, if it could not.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Record one look at the PC. With the screen on every second counts: for the app in front,
    /// or as idle time. `describe` gives a program's display name from its path.
    pub fn tick(
        &mut self,
        now: i64,
        seen: Option<&Foreground>,
        idle_secs: u64,
        screen_on: bool,
        describe: impl Fn(&str) -> Option<String>,
    ) {
        if self.paused {
            return;
        }
        // Looking at the dashboard counts for the app used before it, or as idle without one.
        let own_window = seen.is_some_and(|f| f.exe.eq_ignore_ascii_case(OWN_EXE));
        let before = seen.filter(|_| own_window).and_then(|f| f.behind.as_ref());
        let before = before.map(|path| Foreground {
            path: path.clone(),
            exe: file_name(path).to_string(),
            fullscreen: false,
            playing: false,
            behind: None,
        });
        let seen = if own_window { before.as_ref() } else { seen };
        let observation = Observation {
            app: match seen {
                Some(f) => Some(app_key(&f.path)),
                None => own_window.then(|| IDLE.to_string()),
            },
            screen_on,
            idle_secs,
            watching: seen.is_some_and(|f| f.fullscreen || f.playing),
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
        // A longer gap is sleep, which is no screen time.
        let passed = self.last_tick.replace(now).map_or(0, |last| now - last);
        if let Some(c) = self.current.as_ref().filter(|_| (1..=10).contains(&passed)) {
            *self.in_front.entry(c.app_id).or_default() += passed;
        }
    }

    /// The break reminder to show after a look at the PC, if one is due.
    pub fn break_reminder(
        &mut self,
        now: i64,
        seen: Option<&Foreground>,
        idle_secs: u64,
    ) -> Option<String> {
        let present =
            seen.map(|f| if f.fullscreen || f.playing { now } else { now - idle_secs as i64 });
        let length = self.breaks.observe(now, present, self.break_minutes * 60)?;
        Some(format!(
            "You have been at the screen for {} without a break.",
            minutes_text(length / 60)
        ))
    }

    /// Start a focus session of `minutes` on a category or an app.
    pub fn start_focus(&mut self, now: i64, minutes: i64, target: &FocusTarget) -> Result<()> {
        if !(1..=240).contains(&minutes) {
            return Err(StoreError::Invalid("choose between 1 minute and 4 hours".into()));
        }
        if self.focus.is_some_and(|f| now < f.1) {
            return Err(StoreError::Invalid("a focus session is already running".into()));
        }
        let end = now + minutes * 60;
        self.focus = Some((self.store.add_focus(now, end, target)?, end));
        Ok(())
    }

    /// End the running focus session now. One of under a minute is forgotten.
    pub fn stop_focus(&mut self, now: i64) -> Result<()> {
        if let Some((id, _)) = self.focus.filter(|f| now < f.1) {
            self.store.end_focus(id, now)?;
            self.focus = None;
        }
        Ok(())
    }

    /// The message for a focus session that just ended. Nothing if it ended while the PC slept
    /// or this app was closed.
    pub fn focus_done(&mut self, now: i64) -> Result<Option<String>> {
        let Some((id, _)) = self.focus.take_if(|f| now >= f.1) else { return Ok(None) };
        let Some(f) = self.store.focus_rows(1)?.into_iter().find(|f| f.id == id) else {
            return Ok(None);
        };
        if now - f.end > 60 {
            return Ok(None);
        }
        // The open session is saved every few seconds, so round to the nearest minute.
        let minutes = |seconds: i64| minutes_text((seconds + 30) / 60);
        let result = self.store.focus_result(f)?;
        let mut text = format!(
            "{} of {} went to {}.",
            minutes(result.on_target),
            minutes(result.focus.end - result.focus.start),
            result.name
        );
        if let Some(other) = result.elsewhere.first().filter(|a| a.seconds >= 60) {
            text += &format!(" Next was {} with {}.", other.name, minutes(other.seconds));
        }
        Ok(Some(text))
    }

    /// Whether any screen time has passed since background time was last added.
    pub fn background_due(&self) -> bool {
        !self.in_front.is_empty()
    }

    /// Give every known app that is running (`running` holds lower-case exe names) the screen
    /// time since the last call in which it was not the one in use.
    pub fn add_background(&mut self, day: &str, running: &HashSet<String>) -> Result<()> {
        let in_front = std::mem::take(&mut self.in_front);
        let total: i64 = in_front.values().sum();
        // Programs are told apart by exe name here, so each name counts only once.
        let mut behind: HashMap<String, (i64, i64)> = HashMap::new();
        for (id, exe) in self.store.app_exes()? {
            let exe = exe.to_lowercase();
            if running.contains(&exe)
                && !is_shell_exe(&exe)
                && !NEVER_BACKGROUND.contains(&exe.as_str())
            {
                behind.entry(exe).or_insert((id, total)).1 -= in_front.get(&id).unwrap_or(&0);
            }
        }
        let behind: Vec<(i64, i64)> = behind.into_values().filter(|b| b.1 > 0).collect();
        self.store.add_background(day, &behind)
    }

    /// Last week in one line, once per week and only if anything was recorded. `week` names
    /// the current week; `edges` are the starts of the two weeks before it and of this one.
    pub fn new_weekly_summary(&self, week: &str, edges: [i64; 3]) -> Result<Option<String>> {
        if self.store.setting("summary_sent")?.as_deref() == Some(week) {
            return Ok(None);
        }
        self.store.set_setting("summary_sent", week)?;
        let last = self.store.usage_by_app(edges[1], edges[2])?;
        let total: i64 = last.iter().map(|a| a.seconds).sum();
        let Some(top) = last.iter().find(|a| a.category != IDLE_CATEGORY) else {
            return Ok(None);
        };
        if !self.weekly_summary()? || total < 60 {
            return Ok(None);
        }
        let before = self.store.usage_by_app(edges[0], edges[1])?;
        let before: i64 = before.iter().map(|a| a.seconds).sum();
        let change = (total - before) / 60;
        let compared = match change {
            _ if before == 0 => String::new(),
            0 => ", the same as the week before".to_string(),
            c if c > 0 => format!(", {} more than the week before", minutes_text(c)),
            c => format!(", {} less than the week before", minutes_text(-c)),
        };
        Ok(Some(format!("{}{compared}. Most used: {}.", minutes_text(total / 60), top.name)))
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
        self.focus = None;
        self.store.clear_history()
    }

    /// Register an app the first time, or note where it is now.
    fn know_app(
        &self,
        key: &str,
        seen: &Foreground,
        describe: &dyn Fn(&str) -> Option<String>,
        now: i64,
    ) -> Result<()> {
        let name = || display_name(describe(&seen.path), &seen.exe);
        match self.store.app_id(key)? {
            None => {
                self.store.add_app(key, &seen.path, &seen.exe, &name(), now)?;
            }
            Some(id) if self.store.app_path(id)?.as_deref() != Some(&seen.path) => {
                self.store.set_app_path(id, &seen.path, &name())?;
            }
            Some(_) => {}
        }
        Ok(())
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
                    if app == IDLE {
                        self.store.add_idle(IDLE, at)?;
                    } else if let Some(seen) = seen {
                        self.know_app(&app, seen, describe, at)?;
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
            playing: false,
            behind: None,
        }
    }

    fn run(e: &mut Engine, app: &Foreground, from: i64, to: i64) {
        for t in from..=to {
            e.tick(t, Some(app), 0, true, |_| None);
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
        e.tick(100, Some(&chrome), 0, true, |_| Some("Google Chrome".into()));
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
    fn looking_at_the_dashboard_without_another_app_is_idle_time() {
        let mut e = engine();
        run(&mut e, &app("C:\\a.exe"), 0, 10);
        let own = app("C:\\s\\Screen-Time-Tracker.exe");
        run(&mut e, &own, 11, 60);
        assert!(!e.in_use());
        run(&mut e, &app("C:\\a.exe"), 61, 70);
        e.close();
        assert_eq!(seconds(&e), [("Idle".into(), 50), ("A".into(), 20)]);
        // It is still time at the screen, so not a break either.
        e.set_break_minutes(15).unwrap();
        let due = (0..=900).filter(|&t| e.break_reminder(t, Some(&own), 0).is_some()).count();
        assert_eq!(due, 1);
    }

    #[test]
    fn looking_at_the_dashboard_counts_for_the_app_used_before() {
        let mut e = engine();
        let game = Foreground { fullscreen: true, ..app("C:\\game.exe") };
        let own =
            Foreground { behind: Some("C:\\game.exe".into()), ..app(&format!("C:\\{OWN_EXE}")) };
        run(&mut e, &game, 0, 100);
        run(&mut e, &own, 101, 200);
        run(&mut e, &game, 201, 300);
        // One session: opening the dashboard did not interrupt it.
        assert_eq!(e.now().map(|n| (n.app, n.since)), Some(("Game".into(), 0)));
        // Tracking that starts with the dashboard open knows the app as well.
        e.close();
        run(&mut e, &own, 400, 450);
        // Walking away from it is idle time as usual.
        for t in 451..=1000 {
            e.tick(t, Some(&own), (t - 450) as u64, true, |_| None);
        }
        e.close();
        assert_eq!(seconds(&e), [("Idle".into(), 550), ("Game".into(), 350)]);
    }

    #[test]
    fn every_second_with_the_screen_on_is_in_the_total() {
        let mut e = engine();
        let a = app("C:\\a.exe");
        run(&mut e, &a, 0, 100);
        // Away from second 100 on; noticed after five minutes.
        for t in 101..=1000 {
            e.tick(t, Some(&a), (t - 100) as u64, true, |_| None);
        }
        assert!(!e.in_use());
        // The screen turns itself off, and that does not count.
        for t in 1001..=2000 {
            e.tick(t, Some(&a), (t - 100) as u64, false, |_| None);
        }
        assert_eq!(e.now(), None);
        run(&mut e, &a, 2001, 2101);
        e.close();
        assert_eq!(seconds(&e), [("Idle".into(), 901), ("A".into(), 200)]);
        // Idle time is not a stretch at the screen.
        assert_eq!(e.store.longest_stretch(0, 3000, 300).unwrap(), 100);
        let idle = e.store.usage_by_app(0, 3000).unwrap().remove(0);
        assert_eq!((idle.category.as_str(), idle.exe.as_str()), ("Idle", ""));
    }

    #[test]
    fn background_time_goes_to_running_apps_that_are_not_in_front() {
        let mut e = engine();
        run(&mut e, &app("C:\\Discord.exe"), 0, 10);
        run(&mut e, &app("C:\\old\\code.exe"), 11, 20);
        run(&mut e, &app("C:\\code.exe"), 21, 30);
        run(&mut e, &app("C:\\Windows\\explorer.exe"), 31, 40);
        run(&mut e, &app("C:\\closed.exe"), 41, 50);
        run(&mut e, &app("C:\\game.exe"), 51, 60);
        let running: HashSet<String> =
            ["discord.exe", "code.exe", "explorer.exe", "game.exe", "never-used.exe"]
                .map(String::from)
                .into();
        e.add_background("2026-12-26", &running).unwrap();
        let behind = |e: &Engine| -> Vec<(String, i64)> {
            let apps = e.store.background_by_app("2026-12-26", "2026-12-26").unwrap();
            apps.into_iter().map(|a| (a.name, a.seconds)).collect()
        };
        // Of 60 seconds, each gets the part in which it was not in front.
        let expected = [("Discord".into(), 50), ("Game".into(), 50), ("Code".into(), 40)];
        assert_eq!(behind(&e), expected);
        // The screen is off: nothing is added.
        assert!(!e.background_due());
        for t in 61..=120 {
            e.tick(t, None, 0, false, |_| None);
        }
        assert!(!e.background_due());
        e.add_background("2026-12-26", &running).unwrap();
        assert_eq!(behind(&e), expected);
    }

    #[test]
    fn a_game_behind_the_dashboard_or_behind_nobody_gets_background_time() {
        let mut e = engine();
        run(&mut e, &app("C:\\game.exe"), 0, 30);
        run(&mut e, &app(&format!("C:\\{OWN_EXE}")), 31, 60);
        for t in 61..=90 {
            e.tick(t, None, 0, true, |_| None);
        }
        e.add_background("2026-12-26", &["game.exe".to_string()].into()).unwrap();
        let apps = e.store.background_by_app("2026-12-26", "2026-12-26").unwrap();
        assert_eq!(apps.iter().map(|a| a.seconds).collect::<Vec<_>>(), [60]);
    }

    #[test]
    fn a_video_in_a_window_counts_until_it_stops() {
        let mut e = engine();
        let browser = app("C:\\chrome.exe");
        let video = Foreground { playing: true, ..browser.clone() };
        run(&mut e, &browser, 0, 10);
        for t in 11..=2000 {
            e.tick(t, Some(&video), (t - 10) as u64, true, |_| None);
            assert_eq!(e.now().unwrap().app, "Chrome");
        }
        // The video ended and nobody is there: idle from then on.
        for t in 2001..=2500 {
            e.tick(t, Some(&browser), (t - 10) as u64, true, |_| None);
        }
        e.close();
        assert_eq!(seconds(&e), [("Chrome".into(), 2000), ("Idle".into(), 500)]);
    }

    #[test]
    fn a_focus_session_says_where_its_time_went() {
        let mut e = engine();
        let work = FocusTarget { category: Some("Work".into()), app_id: None };
        e.start_focus(1000, 25, &work).unwrap();
        assert!(e.start_focus(1001, 25, &work).is_err());
        run(&mut e, &app("C:\\code.exe"), 900, 2200);
        run(&mut e, &app("C:\\discord.exe"), 2201, 2380);
        run(&mut e, &app("C:\\code.exe"), 2381, 2499);
        assert_eq!(e.focus_done(2499).unwrap(), None);
        run(&mut e, &app("C:\\code.exe"), 2500, 2600);
        let text = e.focus_done(2500).unwrap().unwrap();
        assert_eq!(text, "22 min of 25 min went to Work. Next was Discord with 3 min.");
        assert_eq!(e.focus_done(2501).unwrap(), None);
        let result = e.store.focus_result(e.store.focus_rows(9).unwrap().remove(0)).unwrap();
        assert_eq!((result.on_target, result.total), (1320, 1500));

        // One app can be the target too; the message is not given late.
        let id = e.store.app_info("c:\\code.exe").unwrap().0;
        let code = FocusTarget { category: None, app_id: Some(id) };
        e.start_focus(3000, 10, &code).unwrap();
        assert_eq!(e.focus_done(9000).unwrap(), None);
        // Stopped early: it keeps the time it had, and a very short one is forgotten.
        e.start_focus(10_000, 10, &code).unwrap();
        let mut e = Engine::new(e.store).unwrap();
        assert!(e.start_focus(10_100, 10, &code).is_err());
        e.stop_focus(10_120).unwrap();
        e.start_focus(11_000, 10, &code).unwrap();
        e.stop_focus(11_020).unwrap();
        assert_eq!(e.focus_done(12_000).unwrap(), None);
        let ends: Vec<i64> = e.store.focus_rows(9).unwrap().iter().map(|f| f.end).collect();
        assert_eq!(ends, [10_120, 3600, 2500]);
        // Neither, both or an unknown target is refused.
        for target in [
            FocusTarget { category: None, app_id: None },
            FocusTarget { category: Some("Work".into()), app_id: Some(id) },
            FocusTarget { category: Some("Nonsense".into()), app_id: None },
            FocusTarget { category: None, app_id: Some(999) },
        ] {
            assert!(e.start_focus(20_000, 25, &target).is_err());
        }
        e.clear_history().unwrap();
        assert!(e.store.focus_rows(9).unwrap().is_empty());
        e.start_focus(20_000, 25, &work).unwrap();
        e.store.delete_before(21_500).unwrap();
        assert!(e.store.focus_rows(9).unwrap().is_empty());
    }

    #[test]
    fn break_reminders_follow_input_and_the_setting() {
        let mut e = engine();
        assert_eq!(e.break_minutes(), 120);
        e.set_break_minutes(30).unwrap();
        let a = app("C:\\a.exe");
        let due: Vec<i64> =
            (0..=1800).filter(|&t| e.break_reminder(t, Some(&a), 0).is_some()).collect();
        assert_eq!(due, [1800]);
        // No input for five minutes is a break, unless something plays in fullscreen.
        assert_eq!(e.break_reminder(2101, Some(&a), 301), None);
        let film = Foreground { fullscreen: true, ..a.clone() };
        let text = (2102..=3902).find_map(|t| e.break_reminder(t, Some(&film), 9999)).unwrap();
        assert_eq!(text, "You have been at the screen for 30 min without a break.");
        let again = Engine::new(e.store).unwrap();
        assert_eq!(again.break_minutes(), 30);
    }

    #[test]
    fn last_week_is_summed_up_once() {
        let mut e = engine();
        let edges = [0, 100_000, 200_000];
        // Nothing recorded yet, and that is not asked again this week.
        assert_eq!(e.new_weekly_summary("w0", edges).unwrap(), None);
        run(&mut e, &app("C:\\a.exe"), 100_000, 107_200);
        run(&mut e, &app("C:\\b.exe"), 107_201, 107_801);
        e.close();
        assert_eq!(e.new_weekly_summary("w0", edges).unwrap(), None);
        let text = e.new_weekly_summary("w1", edges).unwrap().unwrap();
        assert_eq!(text, "2 h 10 min. Most used: A.");
        assert_eq!(e.new_weekly_summary("w1", edges).unwrap(), None);
        run(&mut e, &app("C:\\b.exe"), 0, 3600);
        e.close();
        let text = e.new_weekly_summary("w2", edges).unwrap().unwrap();
        assert_eq!(text, "2 h 10 min, 1 h 10 min more than the week before. Most used: A.");
        e.set_weekly_summary(false).unwrap();
        assert_eq!(e.new_weekly_summary("w3", edges).unwrap(), None);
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
