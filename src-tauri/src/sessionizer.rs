//! Turns one observation per second ("which app is in front, how long since the last
//! input") into sessions: an app, a start and an end.
//!
//! Pure logic with no Windows or database calls, so every rule is unit-tested.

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
}

/// The session state machine.
#[derive(Debug, Clone)]
pub struct Sessionizer {
    /// Without input for this long (and not fullscreen), the user is away.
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

        let away = obs.idle_secs >= self.idle_limit_secs && !obs.fullscreen;
        let app = match (&obs.app, away) {
            (Some(app), false) => app.clone(),
            _ => {
                if let Some(open) = self.open.take() {
                    // When the user went idle, the session really ended when they were last
                    // there. Time spent watching fullscreen before that still counts.
                    let last_input = now - obs.idle_secs as i64;
                    let end = if away { last_input.max(open.present) } else { now };
                    events.push(Event::End { at: end });
                }
                return events;
            }
        };

        let present = if obs.fullscreen { now } else { now - obs.idle_secs as i64 };
        match &mut self.open {
            Some(open) if open.app == app => {
                open.last = now;
                open.present = open.present.max(present);
                events.push(Event::Extend { at: now });
            }
            _ => {
                if self.open.take().is_some() {
                    events.push(Event::End { at: now });
                }
                self.open = Some(Open { app: app.clone(), start: now, last: now, present: now });
                events.push(Event::Start { app, at: now });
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
        Observation { app: Some(app.into()), idle_secs: idle, fullscreen: false }
    }

    fn nothing() -> Observation {
        Observation { app: None, idle_secs: 0, fullscreen: false }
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
    fn going_idle_ends_the_session_at_the_last_input() {
        let mut s = Sessionizer::new(300);
        for t in 1000..1500 {
            s.observe(t, &seen("chrome", (t - 1200).max(0) as u64));
        }
        // 300 s without input at t=1500: the user left at t=1200.
        assert_eq!(s.observe(1500, &seen("chrome", 300)), vec![Event::End { at: 1200 }]);
        assert_eq!(s.current_app(), None);
        // Still idle: nothing new.
        assert!(s.observe(1501, &seen("chrome", 301)).is_empty());
        // Back: a new session.
        assert_eq!(
            s.observe(1600, &seen("chrome", 0)),
            vec![Event::Start { app: "chrome".into(), at: 1600 }]
        );
    }

    #[test]
    fn idle_end_never_goes_before_the_session_start() {
        let mut s = Sessionizer::new(60);
        s.observe(1000, &seen("chrome", 50)); // started while nearly idle
        assert_eq!(s.observe(1005, &seen("chrome", 61)), vec![Event::End { at: 1000 }]);
    }

    #[test]
    fn fullscreen_games_count_without_input() {
        let mut s = Sessionizer::new(300);
        let game = Observation { app: Some("game".into()), idle_secs: 0, fullscreen: true };
        s.observe(0, &game);
        let watching = Observation { idle_secs: 5000, ..game.clone() };
        assert_eq!(s.observe(5, &watching), vec![Event::Extend { at: 5 }]);
    }

    #[test]
    fn leaving_fullscreen_while_idle_keeps_the_watched_time() {
        let mut s = Sessionizer::new(300);
        let film =
            |idle| Observation { app: Some("vlc".into()), idle_secs: idle, fullscreen: true };
        for t in 0..=7200 {
            s.observe(t, &film(t as u64));
        }
        // The film ends and the player leaves fullscreen by itself.
        assert_eq!(s.observe(7201, &seen("vlc", 7201)), vec![Event::End { at: 7200 }]);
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
    fn lock_screen_or_desktop_ends_the_session() {
        let mut s = Sessionizer::new(300);
        s.observe(100, &seen("chrome", 0));
        assert_eq!(s.observe(110, &nothing()), vec![Event::End { at: 110 }]);
        assert!(s.observe(111, &nothing()).is_empty());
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
