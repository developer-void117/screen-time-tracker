//! Notices when someone has used the PC for a long time without a break.

/// Being away this long counts as a break.
pub const BREAK_SECS: i64 = 5 * 60;

/// Follows one stretch of use. Pure logic: the caller supplies every time.
#[derive(Debug, Default)]
pub struct BreakTimer {
    /// Start of the stretch and the last moment the user was there.
    stretch: Option<(i64, i64)>,
    /// Reminders given during this stretch.
    reminders: i64,
}

impl BreakTimer {
    /// Feed one look at the PC. `present` is when the user was last certainly there, if an
    /// app is in use. Returns how long the stretch is when a reminder is due: after every
    /// `limit` seconds, never when `limit` is 0.
    pub fn observe(&mut self, now: i64, present: Option<i64>, limit: i64) -> Option<i64> {
        if let Some((_, last)) = self.stretch {
            let seen = present.unwrap_or(last);
            // Away, asleep, or the clock was turned back.
            if seen - last >= BREAK_SECS || now - seen >= BREAK_SECS || now < last {
                self.stretch = None;
                self.reminders = 0;
            }
        }
        let present = present.filter(|p| now - p < BREAK_SECS)?;
        let (start, last) = self.stretch.get_or_insert((present, present));
        *last = present.max(*last);
        let length = now - *start;
        if limit > 0 && length >= limit * (self.reminders + 1) {
            // Counted from the length, so a shorter new limit gives one reminder, not many.
            self.reminders = length / limit;
            return Some(length);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    /// Uses the PC every second and returns when reminders came.
    fn use_pc(t: &mut BreakTimer, from: i64, to: i64, limit: i64) -> Vec<i64> {
        (from..=to).filter(|&now| t.observe(now, Some(now), limit).is_some()).collect()
    }

    #[test]
    fn reminds_after_every_full_limit() {
        let mut t = BreakTimer::default();
        assert_eq!(use_pc(&mut t, 0, 5 * HOUR, 2 * HOUR), [2 * HOUR, 4 * HOUR]);
    }

    #[test]
    fn a_break_starts_over_but_a_short_pause_does_not() {
        let mut t = BreakTimer::default();
        assert!(use_pc(&mut t, 0, HOUR, 2 * HOUR).is_empty());
        // Four minutes away: the same stretch goes on.
        assert_eq!(use_pc(&mut t, HOUR + 240, 2 * HOUR, 2 * HOUR), [2 * HOUR]);
        // Idle at the PC for five minutes: a break.
        for now in 2 * HOUR..2 * HOUR + 400 {
            assert_eq!(t.observe(now, Some(2 * HOUR), 2 * HOUR), None);
        }
        let back = 2 * HOUR + 400;
        assert_eq!(use_pc(&mut t, back, back + 2 * HOUR, 2 * HOUR), [back + 2 * HOUR]);
    }

    #[test]
    fn sleep_and_a_locked_screen_are_breaks() {
        let mut t = BreakTimer::default();
        use_pc(&mut t, 0, HOUR, 2 * HOUR);
        // The PC slept: no ticks for an hour.
        assert!(use_pc(&mut t, 2 * HOUR, 3 * HOUR, 2 * HOUR).is_empty());
        // Locked: no app in use.
        for now in 3 * HOUR..3 * HOUR + 301 {
            assert_eq!(t.observe(now, None, 2 * HOUR), None);
        }
        let back = 3 * HOUR + 301;
        assert!(use_pc(&mut t, back, back + 2 * HOUR - 1, 2 * HOUR).is_empty());
    }

    #[test]
    fn off_and_changed_limits() {
        let mut t = BreakTimer::default();
        assert!(use_pc(&mut t, 0, 5 * HOUR, 0).is_empty());
        // Turned on late in a long stretch: one reminder, then the normal rhythm.
        assert_eq!(use_pc(&mut t, 5 * HOUR + 1, 6 * HOUR, HOUR), [5 * HOUR + 1, 6 * HOUR]);
        // The clock was turned back.
        assert!(use_pc(&mut t, 10, 100, HOUR).is_empty());
    }
}
