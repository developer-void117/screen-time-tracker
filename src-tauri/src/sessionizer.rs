//! Turns one observation per second ("which app is in front, how long since the last
//! input") into sessions: an app, a start and an end.
//!
//! Pure logic with no Windows or database calls, so every rule is unit-tested.

/// The "app" of time with the screen on but no app in use. No exe path can look like this.
pub const IDLE: &str = "*idle";

/// Without an app in front for less than this (seconds), the app before it goes on.
const SHORT_LOOK: i64 = 10;

/// What the tracker saw on one tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    /// Stable key of the app in front (its exe path), or `None` when no app is in use
    /// (lock screen, bare desktop, no window).
    pub app: Option<String>,
    /// Seconds since the last keyboard, mouse or controller input.
    pub idle_secs: u64,
    /// The app in front covers a whole monitor (games, videos): it counts even without input.
    pub fullscreen: bool,
    /// Nothing counts while the screen is off.
    pub screen_on: bool,
}

/// A change the recorder must persist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A new session began at `at` (unix seconds).
    Start { app: String, at: i64 },
    /// The open session is still running at `at`.
    Extend { at: i64 },
    /// The open session ended at `at`.
    End { at: i64 },
}

#[derive(Debug, Clone)]
struct Open {
    app: String,
    start: i64,
    last: i64,
    /// Latest time the user was certainly there: their last input, or a fullscreen tick.
    present: i64,
    /// Latest time the app itself was in front.
    in_front: i64,
}

/// The session state machine.
#[derive(Debug, Clone)]
pub struct Sessionizer {
    /// Without input for this long (and not fullscreen), the user is away and time is idle.
    pub idle_limit_secs: u64,
    /// A longer gap between ticks means the PC slept or the tracker was suspended.
    pub max_gap_secs: i64,
    open: Option<Open>,
}

impl Sessionizer {
    /// A sessionizer with the given idle limit and a 10 second sleep-detection gap.
    pub fn new(idle_limit_secs: u64) -> Self {
        Self { idle_limit_secs, max_gap_secs: 10, open: None }
    }

    /// The key of the app in the open session, if any.
    pub fn current_app(&self) -> Option<&str> {
        self.open.as_ref().map(|o| o.app.as_str())
    }

    /// Start of the open session, if any.
    pub fn current_start(&self) -> Option<i64> {
        self.open.as_ref().map(|o| o.start)
    }

    /// Feed one observation taken at `now` (unix seconds).
    pub fn observe(&mut self, now: i64, obs: &Observation) -> Vec<Event> {
        let mut events = Vec::new();

        // The PC slept (or the clock jumped): the session ended at the last tick we saw.
        if let Some(open) = &self.open
            && (now - open.last > self.max_gap_secs || now < open.last)
        {
            events.push(Event::End { at: open.last });
            self.open = None;
        }

        if !obs.screen_on {
            if self.open.take().is_some() {
                events.push(Event::End { at: now });
            }
            return events;
        }

        let last_input = now - obs.idle_secs as i64;
        let away = obs.idle_secs >= self.idle_limit_secs && !obs.fullscreen;
        // What to record, and since when it was already so.
        let (app, since) = match (&obs.app, &self.open) {
            (Some(app), _) if !away => (app.as_str(), now),
            // Time spent watching fullscreen before the user went away still counts for the app.
            (_, Some(open)) if away => (IDLE, last_input.max(open.present)),
            // The Start menu or the taskbar for a moment: still the same app.
            (None, Some(open)) if now - open.in_front < SHORT_LOOK && !away => {
                (open.app.as_str(), now)
            }
            (None, Some(open)) => (IDLE, open.in_front),
            _ => (IDLE, now),
        };
        let app = app.to_string();
        let in_front = obs.app.is_some() || app == IDLE;
        let present = if obs.fullscreen { now } else { last_input };

        match &mut self.open {
            Some(open) if open.app == app => {
                open.last = now;
                open.present = open.present.max(present);
                if in_front {
                    open.in_front = now;
                }
                events.push(Event::Extend { at: now });
            }
            _ => {
                let start = match self.open.take() {
                    Some(open) => {
                        let at = since.clamp(open.start, now);
                        events.push(Event::End { at });
                        at
                    }
                    None => now,
                };
                self.open =
                    Some(Open { app: app.clone(), start, last: now, present: now, in_front: now });
                events.push(Event::Start { app, at: start });
            }
        }
        events
    }

    /// End the open session at its last tick (tracking paused, app quitting).
    pub fn close(&mut self) -> Vec<Event> {
        self.open.take().map(|o| vec![Event::End { at: o.last }]).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(app: &str, idle: u64) -> Observation {
        Observation { app: Some(app.into()), idle_secs: idle, fullscreen: false, screen_on: true }
    }

    /// The app before ended and idle time began, both at `at`.
    fn to_idle(at: i64) -> Vec<Event> {
        vec![Event::End { at }, Event::Start { app: IDLE.into(), at }]
    }

    fn nothing() -> Observation {
        Observation { app: None, idle_secs: 0, fullscreen: false, screen_on: true }
    }

    #[test]
    fn same_app_extends_one_session() {
        let mut s = Sessionizer::new(300);
        assert_eq!(
            s.observe(100, &seen("chrome", 0)),
            vec![Event::Start { app: "chrome".into(), at: 100 }]
        );
        assert_eq!(s.observe(101, &seen("chrome", 1)), vec![Event::Extend { at: 101 }]);
        assert_eq!(s.current_app(), Some("chrome"));
        assert_eq!(s.current_start(), Some(100));
    }

    #[test]
    fn switching_apps_ends_and_starts() {
        let mut s = Sessionizer::new(300);
        s.observe(100, &seen("chrome", 0));
        assert_eq!(
            s.observe(105, &seen("code", 0)),
            vec![Event::End { at: 105 }, Event::Start { app: "code".into(), at: 105 }]
        );
    }

    #[test]
    fn time_away_is_idle_since_the_last_input() {
        let mut s = Sessionizer::new(300);
        for t in 1000..1500 {
            s.observe(t, &seen("chrome", (t - 1200).max(0) as u64));
        }
        // 300 s without input at t=1500: the user left at t=1200.
        assert_eq!(s.observe(1500, &seen("chrome", 300)), to_idle(1200));
        assert_eq!(s.current_app(), Some(IDLE));
        assert_eq!(s.observe(1501, &seen("chrome", 301)), vec![Event::Extend { at: 1501 }]);
        // Back: idle time ends where the new session starts.
        assert_eq!(
            s.observe(1505, &seen("chrome", 0)),
            vec![Event::End { at: 1505 }, Event::Start { app: "chrome".into(), at: 1505 }]
        );
    }

    #[test]
    fn idle_end_never_goes_before_the_session_start() {
        let mut s = Sessionizer::new(60);
        s.observe(1000, &seen("chrome", 50)); // started while nearly idle
        assert_eq!(s.observe(1005, &seen("chrome", 61)), to_idle(1000));
    }

    #[test]
    fn fullscreen_games_count_without_input() {
        let mut s = Sessionizer::new(300);
        let game = Observation {
            app: Some("game".into()),
            idle_secs: 0,
            fullscreen: true,
            screen_on: true,
        };
        s.observe(0, &game);
        let watching = Observation { idle_secs: 5000, ..game.clone() };
        assert_eq!(s.observe(5, &watching), vec![Event::Extend { at: 5 }]);
    }

    #[test]
    fn leaving_fullscreen_while_idle_keeps_the_watched_time() {
        let mut s = Sessionizer::new(300);
        let film = |idle| Observation {
            app: Some("vlc".into()),
            idle_secs: idle,
            fullscreen: true,
            screen_on: true,
        };
        for t in 0..=7200 {
            s.observe(t, &film(t as u64));
        }
        // The film ends and the player leaves fullscreen by itself.
        assert_eq!(s.observe(7201, &seen("vlc", 7201)), to_idle(7200));
    }

    #[test]
    fn sleep_gap_ends_the_session_at_the_last_tick() {
        let mut s = Sessionizer::new(300);
        s.observe(100, &seen("chrome", 0));
        s.observe(101, &seen("chrome", 0));
        // Woke up an hour later, same app in front.
        assert_eq!(
            s.observe(3700, &seen("chrome", 0)),
            vec![Event::End { at: 101 }, Event::Start { app: "chrome".into(), at: 3700 }]
        );
    }

    #[test]
    fn clock_going_backwards_ends_the_session() {
        let mut s = Sessionizer::new(300);
        s.observe(100, &seen("chrome", 0));
        let events = s.observe(50, &seen("chrome", 0));
        assert_eq!(events[0], Event::End { at: 100 });
    }

    #[test]
    fn the_desktop_or_lock_screen_is_idle_unless_it_is_a_short_look() {
        let mut s = Sessionizer::new(300);
        s.observe(100, &seen("chrome", 0));
        // The Start menu for a few seconds: still the same session.
        for t in 101..=109 {
            assert_eq!(s.observe(t, &nothing()), vec![Event::Extend { at: t }]);
        }
        assert_eq!(s.observe(110, &seen("chrome", 0)), vec![Event::Extend { at: 110 }]);
        for t in 111..=119 {
            s.observe(t, &nothing());
        }
        // Longer than that: idle since the app was last in front.
        assert_eq!(s.observe(120, &nothing()), to_idle(110));
        assert_eq!(s.observe(121, &nothing()), vec![Event::Extend { at: 121 }]);
    }

    #[test]
    fn nothing_counts_while_the_screen_is_off() {
        let mut s = Sessionizer::new(300);
        let off = Observation { screen_on: false, ..seen("chrome", 0) };
        s.observe(100, &seen("chrome", 0));
        assert_eq!(s.observe(105, &off), vec![Event::End { at: 105 }]);
        assert!(s.observe(106, &off).is_empty());
        // Away when it turns on again: idle from now, not from the last input.
        assert_eq!(
            s.observe(107, &seen("chrome", 900)),
            vec![Event::Start { app: IDLE.into(), at: 107 }]
        );
    }

    #[test]
    fn close_ends_at_the_last_tick() {
        let mut s = Sessionizer::new(300);
        s.observe(100, &seen("chrome", 0));
        s.observe(105, &seen("chrome", 0));
        assert_eq!(s.close(), vec![Event::End { at: 105 }]);
        assert!(s.close().is_empty());
    }
}
