//! Local SQLite storage: apps, sessions, limits and settings. Nothing leaves the PC.

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::categories::{IDLE_CATEGORY, OWN_EXE, default_category, is_category};

/// Storage errors, shown to the user as a short message.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// One app and its time in a range.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AppUsage {
    pub app_id: i64,
    pub name: String,
    pub exe: String,
    pub category: String,
    pub seconds: i64,
    pub limit_minutes: Option<i64>,
    /// Left out of every list, chart and total, but still recorded.
    pub hidden: bool,
}

/// Reads `id, name, exe, category, limit_minutes, seconds, hidden`.
fn usage_row(r: &Row) -> rusqlite::Result<AppUsage> {
    Ok(AppUsage {
        app_id: r.get(0)?,
        name: r.get(1)?,
        exe: r.get(2)?,
        category: r.get(3)?,
        limit_minutes: r.get(4)?,
        seconds: r.get(5)?,
        hidden: r.get(6)?,
    })
}

/// One app in front without interruption.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Segment {
    pub app_id: i64,
    pub start: i64,
    pub end: i64,
}

/// What a focus session is for: a category or one app.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FocusTarget {
    pub category: Option<String>,
    pub app_id: Option<i64>,
}

/// A stretch of time set aside for something.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Focus {
    pub id: i64,
    pub start: i64,
    /// When it ended or will end.
    pub end: i64,
    pub target: FocusTarget,
}

/// A focus session and where its time went, so far if it is still running.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FocusResult {
    #[serde(flatten)]
    pub focus: Focus,
    /// Name of the category or app.
    pub name: String,
    pub on_target: i64,
    pub total: i64,
    /// The other apps and idle time, longest first.
    pub elsewhere: Vec<AppUsage>,
}

/// Looking away from an app for this long (seconds) does not split it in the timeline.
const SAME_SEGMENT: i64 = 60;

/// The most time in `spans` (start and end, oldest first) without a gap of `pause` or more.
pub fn longest(spans: &[(i64, i64)], pause: i64) -> i64 {
    let (mut longest, mut stretch, mut last_end) = (0, 0, i64::MIN);
    for &(start, end) in spans {
        if start.saturating_sub(last_end) >= pause {
            stretch = 0;
        }
        stretch += end - start;
        longest = longest.max(stretch);
        last_end = end;
    }
    longest
}

/// Seconds per category and per app inside one time bucket (an hour, a day).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Bucket {
    pub start: i64,
    pub end: i64,
    pub by_category: BTreeMap<String, i64>,
    /// Keyed by app id.
    pub by_app: BTreeMap<i64, i64>,
}

/// A raw session for export.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SessionRow {
    pub app: String,
    pub exe: String,
    pub category: String,
    pub start: i64,
    pub end: i64,
}

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
-- Safe with WAL, and spares the disk a forced flush on every save.
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS apps (
    id INTEGER PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    exe TEXT NOT NULL,
    name TEXT NOT NULL,
    category TEXT NOT NULL,
    limit_minutes INTEGER,
    first_seen INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
    id INTEGER PRIMARY KEY,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    start INTEGER NOT NULL,
    end INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_by_time ON sessions(start, end);
CREATE TABLE IF NOT EXISTS background (
    day TEXT NOT NULL,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    seconds INTEGER NOT NULL,
    PRIMARY KEY (day, app_id)
);
CREATE TABLE IF NOT EXISTS focus (
    id INTEGER PRIMARY KEY,
    start INTEGER NOT NULL,
    end INTEGER NOT NULL,
    category TEXT,
    app_id INTEGER REFERENCES apps(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS category_limits (
    category TEXT PRIMARY KEY,
    minutes INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

/// The app's database.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (or create) the database file.
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    /// An empty in-memory database (tests).
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(SCHEMA)?;
        // Databases from before 0.3.0 do not know where an app is installed.
        let known: bool = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('apps') WHERE name = 'path'",
            [],
            |r| r.get(0),
        )?;
        if !known {
            // The key is the path in lower case, unless parts of it were left out.
            conn.execute_batch(
                "ALTER TABLE apps ADD COLUMN path TEXT;
                 UPDATE apps SET path = key WHERE instr(key, '\\') > 0
                    AND instr(key, '*') = 0 AND instr(key, '\\windowsapps\\') = 0;",
            )?;
        }
        // Databases from before 0.7.0 cannot hide apps.
        let can_hide: bool = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('apps') WHERE name = 'hidden'",
            [],
            |r| r.get(0),
        )?;
        if !can_hide {
            conn.execute_batch("ALTER TABLE apps ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;")?;
        }
        // Rows left behind by a crash within the first seconds of a session.
        conn.execute("DELETE FROM sessions WHERE end <= start", [])?;
        Ok(Self { conn })
    }

    /// The id of an already known app.
    pub fn app_id(&self, key: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row("SELECT id FROM apps WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// Register an app the first time it is seen; return its id.
    pub fn add_app(&self, key: &str, path: &str, exe: &str, name: &str, now: i64) -> Result<i64> {
        self.conn.execute(
            "INSERT OR IGNORE INTO apps (key, exe, name, category, first_seen, path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![key, exe, name, default_category(path, exe), now, path],
        )?;
        Ok(self.app_id(key)?.expect("app row exists after insert"))
    }

    /// Make sure idle time has its row among the apps.
    pub fn add_idle(&self, key: &str, now: i64) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO apps (key, exe, name, category, first_seen)
             VALUES (?1, '', ?2, ?2, ?3)",
            params![key, IDLE_CATEGORY, now],
        )?;
        Ok(())
    }

    /// Where an app was last seen, if known.
    pub fn app_path(&self, app_id: i64) -> Result<Option<String>> {
        let path =
            self.conn.query_row("SELECT path FROM apps WHERE id = ?1", [app_id], |r| r.get(0));
        Ok(path.optional()?.flatten())
    }

    /// Remember where an app is now and what it calls itself there (after an update).
    pub fn set_app_path(&self, app_id: i64, path: &str, name: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE apps SET path = ?2, name = ?3 WHERE id = ?1",
            params![app_id, path, name],
        )?;
        Ok(())
    }

    /// Id, display name and category of a known app.
    pub fn app_info(&self, key: &str) -> Result<(i64, String, String)> {
        Ok(self.conn.query_row(
            "SELECT id, name, category FROM apps WHERE key = ?1",
            [key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?)
    }

    /// Make every write fail (tests of error handling).
    #[cfg(test)]
    pub fn set_read_only(&self, on: bool) {
        self.conn.pragma_update(None, "query_only", on).unwrap();
    }

    /// Begin a session; returns its id.
    pub fn start_session(&self, app_id: i64, at: i64) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO sessions (app_id, start, end) VALUES (?1, ?2, ?2)",
            params![app_id, at],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Move a session's end. A session with no length left is deleted.
    pub fn set_session_end(&self, session_id: i64, end: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET end = MAX(start, ?2) WHERE id = ?1",
            params![session_id, end],
        )?;
        self.conn.execute("DELETE FROM sessions WHERE id = ?1 AND end <= start", [session_id])?;
        Ok(())
    }

    /// Time per app in `[from, to)`, longest first. Sessions are clipped to the range.
    pub fn usage_by_app(&self, from: i64, to: i64) -> Result<Vec<AppUsage>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.name, a.exe, a.category, a.limit_minutes,
                    SUM(MIN(s.end, ?2) - MAX(s.start, ?1)) AS secs, a.hidden
             FROM sessions s JOIN apps a ON a.id = s.app_id
             WHERE s.end > ?1 AND s.start < ?2 AND lower(a.exe) <> ?3 AND NOT a.hidden
             GROUP BY a.id
             HAVING secs > 0
             ORDER BY secs DESC, a.name",
        )?;
        let rows = stmt.query_map(params![from, to, OWN_EXE], usage_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Every known app with its time in `[from, to)` (0 if unused), longest first.
    pub fn all_apps(&self, from: i64, to: i64) -> Result<Vec<AppUsage>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.name, a.exe, a.category, a.limit_minutes,
                    COALESCE(SUM(MIN(s.end, ?2) - MAX(s.start, ?1)), 0) AS secs, a.hidden
             FROM apps a
             LEFT JOIN sessions s ON s.app_id = a.id AND s.end > ?1 AND s.start < ?2
             WHERE lower(a.exe) <> ?3
             GROUP BY a.id
             ORDER BY secs DESC, a.name",
        )?;
        let rows = stmt.query_map(params![from, to, OWN_EXE], usage_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Seconds per category and app in each consecutive bucket; `bounds` are bucket edges
    /// (n + 1 edges give n buckets). Sessions spanning edges are split between buckets.
    pub fn buckets(&self, bounds: &[i64]) -> Result<Vec<Bucket>> {
        let mut buckets: Vec<Bucket> = bounds
            .windows(2)
            .map(|w| Bucket {
                start: w[0],
                end: w[1],
                by_category: BTreeMap::new(),
                by_app: BTreeMap::new(),
            })
            .collect();
        let (Some(&from), Some(&to)) = (bounds.first(), bounds.last()) else {
            return Ok(buckets);
        };
        let mut stmt = self.conn.prepare(
            "SELECT a.category, s.start, s.end, a.id FROM sessions s JOIN apps a ON a.id = s.app_id
             WHERE s.end > ?1 AND s.start < ?2 AND lower(a.exe) <> ?3 AND NOT a.hidden",
        )?;
        let sessions = stmt.query_map(params![from, to, OWN_EXE], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        for session in sessions {
            let (category, start, end, app_id) = session?;
            for bucket in &mut buckets {
                let overlap = end.min(bucket.end) - start.max(bucket.start);
                if overlap > 0 {
                    *bucket.by_category.entry(category.clone()).or_insert(0) += overlap;
                    *bucket.by_app.entry(app_id).or_insert(0) += overlap;
                }
            }
        }
        Ok(buckets)
    }

    /// The most time apps were used in `[from, to)` without a gap of `pause` seconds or more.
    pub fn longest_stretch(&self, from: i64, to: i64, pause: i64) -> Result<i64> {
        let sessions = self.sessions(from, to)?;
        let used = sessions.iter().filter(|s| s.category != IDLE_CATEGORY);
        let spans: Vec<_> = used.map(|s| (s.start, s.end)).collect();
        Ok(longest(&spans, pause))
    }

    /// Which app was in front when, in `[from, to)`, oldest first.
    pub fn timeline(&self, from: i64, to: i64) -> Result<Vec<Segment>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, MAX(s.start, ?1), MIN(s.end, ?2)
             FROM sessions s JOIN apps a ON a.id = s.app_id
             WHERE s.end > ?1 AND s.start < ?2 AND lower(a.exe) <> ?3 AND NOT a.hidden
             ORDER BY s.start",
        )?;
        let rows = stmt.query_map(params![from, to, OWN_EXE], |r| {
            Ok(Segment { app_id: r.get(0)?, start: r.get(1)?, end: r.get(2)? })
        })?;
        let mut segments: Vec<Segment> = Vec::new();
        for next in rows {
            let next = next?;
            match segments.last_mut() {
                Some(last)
                    if last.app_id == next.app_id && next.start - last.end <= SAME_SEGMENT =>
                {
                    last.end = next.end;
                }
                _ => segments.push(next),
            }
        }
        Ok(segments)
    }

    /// Start and end of one app's sessions in `[from, to)`, clipped, oldest first. Also for
    /// a hidden app.
    pub fn app_spans(&self, app_id: i64, from: i64, to: i64) -> Result<Vec<(i64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT MAX(start, ?2), MIN(end, ?3) FROM sessions
             WHERE app_id = ?1 AND end > ?2 AND start < ?3 ORDER BY start",
        )?;
        let rows = stmt.query_map([app_id, from, to], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Leave an app out of every list, chart and total, or show it again.
    pub fn set_hidden(&self, app_id: i64, hidden: bool) -> Result<()> {
        self.conn.execute("UPDATE apps SET hidden = ?2 WHERE id = ?1", params![app_id, hidden])?;
        Ok(())
    }

    /// Sessions in `[from, to)`, clipped, oldest first (CSV export).
    pub fn sessions(&self, from: i64, to: i64) -> Result<Vec<SessionRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.name, a.exe, a.category, MAX(s.start, ?1), MIN(s.end, ?2)
             FROM sessions s JOIN apps a ON a.id = s.app_id
             WHERE s.end > ?1 AND s.start < ?2 AND lower(a.exe) <> ?3 AND NOT a.hidden AND s.end > s.start ORDER BY s.start",
        )?;
        let rows = stmt.query_map(params![from, to, OWN_EXE], |r| {
            Ok(SessionRow {
                app: r.get(0)?,
                exe: r.get(1)?,
                category: r.get(2)?,
                start: r.get(3)?,
                end: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Change an app's category.
    pub fn set_category(&self, app_id: i64, category: &str) -> Result<()> {
        if !is_category(category) {
            return Err(StoreError::Invalid(format!("unknown category: {category}")));
        }
        self.conn
            .execute("UPDATE apps SET category = ?2 WHERE id = ?1", params![app_id, category])?;
        Ok(())
    }

    /// Set or clear an app's daily limit (minutes).
    pub fn set_app_limit(&self, app_id: i64, minutes: Option<i64>) -> Result<()> {
        let minutes = validate_minutes(minutes)?;
        self.conn.execute(
            "UPDATE apps SET limit_minutes = ?2 WHERE id = ?1",
            params![app_id, minutes],
        )?;
        Ok(())
    }

    /// Set or clear a category's daily limit (minutes).
    pub fn set_category_limit(&self, category: &str, minutes: Option<i64>) -> Result<()> {
        if !is_category(category) {
            return Err(StoreError::Invalid(format!("unknown category: {category}")));
        }
        match validate_minutes(minutes)? {
            Some(m) => self.conn.execute(
                "INSERT INTO category_limits (category, minutes) VALUES (?1, ?2)
                 ON CONFLICT(category) DO UPDATE SET minutes = excluded.minutes",
                params![category, m],
            )?,
            None => {
                self.conn.execute("DELETE FROM category_limits WHERE category = ?1", [category])?
            }
        };
        Ok(())
    }

    /// Category limits (minutes per day).
    pub fn category_limits(&self) -> Result<BTreeMap<String, i64>> {
        let mut stmt = self.conn.prepare("SELECT category, minutes FROM category_limits")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// A stored setting.
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// Store a setting.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Id and exe name of every known app, newest first.
    pub fn app_exes(&self) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare_cached("SELECT id, exe FROM apps ORDER BY id DESC")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Add the seconds that apps were open but not in use, by app id. `day` is a local `YYYY-MM-DD`.
    pub fn add_background(&self, day: &str, apps: &[(i64, i64)]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (id, seconds) in apps {
            tx.execute(
                "INSERT INTO background (day, app_id, seconds) VALUES (?1, ?2, ?3)
                 ON CONFLICT(day, app_id) DO UPDATE SET seconds = seconds + excluded.seconds",
                params![day, id, seconds],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// Background time per app from `first` to `last` (local days, both included).
    pub fn background_by_app(&self, first: &str, last: &str) -> Result<Vec<AppUsage>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.name, a.exe, a.category, a.limit_minutes, SUM(b.seconds) AS secs,
                    a.hidden
             FROM background b JOIN apps a ON a.id = b.app_id
             WHERE b.day BETWEEN ?1 AND ?2 AND NOT a.hidden
             GROUP BY a.id
             ORDER BY secs DESC, a.name",
        )?;
        let rows = stmt.query_map([first, last], usage_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Save a focus session with its planned end; returns its id.
    pub fn add_focus(&self, start: i64, end: i64, target: &FocusTarget) -> Result<i64> {
        let known = match (&target.category, target.app_id) {
            (Some(c), None) => is_category(c),
            (None, Some(id)) => {
                self.conn
                    .query_row("SELECT COUNT(*) FROM apps WHERE id = ?1", [id], |r| r.get(0))?
            }
            _ => false,
        };
        if !known {
            return Err(StoreError::Invalid("choose a category or an app to focus on".into()));
        }
        self.conn.execute(
            "INSERT INTO focus (start, end, category, app_id) VALUES (?1, ?2, ?3, ?4)",
            params![start, end, target.category, target.app_id],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// End a focus session early, and forget it if it lasted under a minute.
    pub fn end_focus(&self, id: i64, end: i64) -> Result<()> {
        self.conn.execute("UPDATE focus SET end = ?2 WHERE id = ?1", [id, end])?;
        self.conn.execute("DELETE FROM focus WHERE id = ?1 AND end - start < 60", [id])?;
        Ok(())
    }

    /// The last `count` focus sessions, newest first.
    pub fn focus_rows(&self, count: i64) -> Result<Vec<Focus>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, start, end, category, app_id FROM focus ORDER BY start DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([count], |r| {
            let target = FocusTarget { category: r.get(3)?, app_id: r.get(4)? };
            Ok(Focus { id: r.get(0)?, start: r.get(1)?, end: r.get(2)?, target })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Where the time of a focus session went.
    pub fn focus_result(&self, focus: Focus) -> Result<FocusResult> {
        let FocusTarget { category, app_id } = &focus.target;
        let name = match (category, app_id) {
            (Some(c), _) => c.clone(),
            (_, id) => {
                self.conn.query_row("SELECT name FROM apps WHERE id = ?1", [id], |r| r.get(0))?
            }
        };
        let apps = self.usage_by_app(focus.start, focus.end)?;
        let total = apps.iter().map(|a| a.seconds).sum();
        let (on, elsewhere): (Vec<_>, Vec<_>) = apps
            .into_iter()
            .partition(|a| Some(a.app_id) == *app_id || Some(&a.category) == category.as_ref());
        let on_target = on.iter().map(|a| a.seconds).sum();
        Ok(FocusResult { focus, name, on_target, total, elsewhere })
    }

    /// Delete background time from before `day`.
    pub fn delete_background_before(&self, day: &str) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM background WHERE day < ?1", [day])?)
    }

    /// Delete sessions and focus sessions that ended by `cutoff`. Apps stay, with their categories and limits.
    pub fn delete_before(&self, cutoff: i64) -> Result<usize> {
        self.conn.execute("DELETE FROM focus WHERE end <= ?1", [cutoff])?;
        Ok(self.conn.execute("DELETE FROM sessions WHERE end <= ?1", [cutoff])?)
    }

    /// Delete every session and app, with the apps' own categories and limits. Category
    /// limits and settings stay.
    pub fn clear_history(&self) -> Result<()> {
        self.conn.execute_batch(
            "DELETE FROM sessions; DELETE FROM background; DELETE FROM focus; DELETE FROM apps;",
        )?;
        Ok(())
    }
}

fn validate_minutes(minutes: Option<i64>) -> Result<Option<i64>> {
    match minutes {
        Some(m) if !(1..=24 * 60).contains(&m) => {
            Err(StoreError::Invalid("a limit must be between 1 minute and 24 hours".into()))
        }
        other => Ok(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with_apps() -> (Store, i64, i64) {
        let s = Store::open_in_memory().unwrap();
        let chrome = s
            .add_app("c:\\chrome.exe", "C:\\chrome.exe", "chrome.exe", "Google Chrome", 0)
            .unwrap();
        let game = s
            .add_app(
                "d:\\steamapps\\common\\hades\\hades.exe",
                "D:\\steamapps\\common\\Hades\\Hades.exe",
                "Hades.exe",
                "Hades",
                0,
            )
            .unwrap();
        (s, chrome, game)
    }

    fn session(s: &Store, app: i64, start: i64, end: i64) {
        let id = s.start_session(app, start).unwrap();
        s.set_session_end(id, end).unwrap();
    }

    #[test]
    fn apps_get_a_default_category_and_are_added_once() {
        let (s, chrome, game) = store_with_apps();
        assert_eq!(
            s.add_app("c:\\chrome.exe", "C:\\chrome.exe", "chrome.exe", "Other name", 5).unwrap(),
            chrome
        );
        let apps = s.all_apps(0, 10).unwrap();
        let cat = |id| apps.iter().find(|a| a.app_id == id).unwrap().category.clone();
        assert_eq!(cat(chrome), "Browsing");
        assert_eq!(cat(game), "Games");
    }

    #[test]
    fn usage_is_clipped_to_the_range_and_sorted() {
        let (s, chrome, game) = store_with_apps();
        session(&s, chrome, 50, 150); // 50 s inside [100, 200)
        session(&s, game, 120, 400); // 80 s inside
        session(&s, chrome, 500, 600); // outside
        let usage = s.usage_by_app(100, 200).unwrap();
        assert_eq!(
            usage.iter().map(|u| (u.app_id, u.seconds)).collect::<Vec<_>>(),
            vec![(game, 80), (chrome, 50)]
        );
    }

    #[test]
    fn zero_length_sessions_are_deleted() {
        let (s, chrome, _) = store_with_apps();
        let id = s.start_session(chrome, 100).unwrap();
        // Still open, nothing recorded yet: it must not show up in an export either.
        assert!(s.sessions(0, 1000).unwrap().is_empty());
        s.set_session_end(id, 100).unwrap();
        assert!(s.usage_by_app(0, 1000).unwrap().is_empty());
        assert!(s.sessions(0, 1000).unwrap().is_empty());
    }

    #[test]
    fn buckets_split_sessions_across_edges() {
        let (s, chrome, game) = store_with_apps();
        session(&s, chrome, 3500, 3700); // 100 s in hour 0, 100 s in hour 1
        session(&s, game, 3600, 3660);
        let b = s.buckets(&[0, 3600, 7200]).unwrap();
        assert_eq!(b[0].by_category.get("Browsing"), Some(&100));
        assert_eq!(b[1].by_category.get("Browsing"), Some(&100));
        assert_eq!(b[1].by_category.get("Games"), Some(&60));
        assert!(s.buckets(&[]).unwrap().is_empty());
    }

    #[test]
    fn categories_and_limits_are_validated() {
        let (s, chrome, _) = store_with_apps();
        s.set_category(chrome, "Work").unwrap();
        assert!(s.set_category(chrome, "Nonsense").is_err());
        s.set_app_limit(chrome, Some(90)).unwrap();
        assert!(s.set_app_limit(chrome, Some(0)).is_err());
        assert!(s.set_app_limit(chrome, Some(24 * 60 + 1)).is_err());
        s.set_category_limit("Games", Some(120)).unwrap();
        assert_eq!(s.category_limits().unwrap().get("Games"), Some(&120));
        s.set_category_limit("Games", None).unwrap();
        assert!(s.category_limits().unwrap().is_empty());
        let app = &s.all_apps(0, 1).unwrap().into_iter().find(|a| a.app_id == chrome).unwrap();
        assert_eq!((app.category.as_str(), app.limit_minutes), ("Work", Some(90)));
    }

    #[test]
    fn settings_and_clearing_history() {
        let (s, chrome, _) = store_with_apps();
        session(&s, chrome, 0, 10);
        assert_eq!(s.setting("idle_minutes").unwrap(), None);
        s.set_setting("idle_minutes", "5").unwrap();
        s.set_setting("idle_minutes", "3").unwrap();
        assert_eq!(s.setting("idle_minutes").unwrap().as_deref(), Some("3"));
        s.clear_history().unwrap();
        assert!(s.all_apps(0, 100).unwrap().is_empty());
        assert_eq!(s.setting("idle_minutes").unwrap().as_deref(), Some("3"));
    }

    #[test]
    fn old_sessions_are_deleted_but_apps_stay() {
        let (s, chrome, game) = store_with_apps();
        session(&s, chrome, 0, 100);
        session(&s, game, 90, 110); // spans the cutoff
        session(&s, chrome, 200, 300);
        s.set_app_limit(chrome, Some(30)).unwrap();
        assert_eq!(s.delete_before(100).unwrap(), 1);
        let left: Vec<_> = s.sessions(0, 1000).unwrap().iter().map(|r| r.start).collect();
        assert_eq!(left, [90, 200]);
        let apps = s.all_apps(0, 1000).unwrap();
        assert_eq!(apps.iter().find(|a| a.app_id == chrome).unwrap().limit_minutes, Some(30));
        assert_eq!(s.delete_before(100).unwrap(), 0);
    }

    #[test]
    fn this_app_itself_is_never_shown() {
        // Versions before 0.5.1 recorded it.
        let (s, chrome, _) = store_with_apps();
        let own =
            s.add_app("c:\\s\\own", "C:\\s\\own", "Screen-Time-Tracker.exe", "Tracker", 0).unwrap();
        session(&s, own, 0, 50);
        session(&s, chrome, 50, 80);
        let usage = s.usage_by_app(0, 100).unwrap();
        assert_eq!(usage.iter().map(|a| a.app_id).collect::<Vec<_>>(), [chrome]);
        assert!(s.all_apps(0, 100).unwrap().iter().all(|a| a.app_id != own));
        assert_eq!(s.buckets(&[0, 100]).unwrap()[0].by_category.values().sum::<i64>(), 30);
        assert_eq!(s.sessions(0, 100).unwrap().len(), 1);
    }

    #[test]
    fn background_time_adds_up_per_day_and_is_cleaned_up() {
        let (s, chrome, game) = store_with_apps();
        s.add_background("2026-12-01", &[(chrome, 60), (game, 60)]).unwrap();
        s.add_background("2026-12-02", &[(chrome, 60)]).unwrap();
        s.add_background("2026-12-02", &[(chrome, 60)]).unwrap();
        let time = |first, last| -> Vec<(i64, i64)> {
            let apps = s.background_by_app(first, last).unwrap();
            apps.iter().map(|a| (a.app_id, a.seconds)).collect()
        };
        assert_eq!(time("2026-12-01", "2026-12-02"), [(chrome, 180), (game, 60)]);
        assert_eq!(time("2026-12-02", "2026-12-02"), [(chrome, 120)]);
        // It is not screen time.
        assert!(s.usage_by_app(0, i64::MAX).unwrap().is_empty());
        assert_eq!(s.delete_background_before("2026-12-02").unwrap(), 2);
        assert_eq!(time("2026-01-01", "2026-12-31"), [(chrome, 120)]);
        s.clear_history().unwrap();
        assert!(time("2026-01-01", "2026-12-31").is_empty());
    }

    #[test]
    fn databases_from_older_versions_are_upgraded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite3");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(SCHEMA).unwrap();
        old.execute("INSERT INTO apps (key, exe, name, category, first_seen) VALUES ('k', 'x.exe', 'X', 'Work', 0)", []).unwrap();
        old.execute("INSERT INTO apps (key, exe, name, category, first_seen) VALUES ('c:\\y.exe', 'y.exe', 'Y', 'Work', 0)", []).unwrap();
        drop(old);
        for _ in 0..2 {
            let s = Store::open(&path).unwrap();
            let (id, name, category) = s.app_info("k").unwrap();
            assert_eq!((name.as_str(), category.as_str()), ("X", "Work"));
            assert_eq!(s.app_path(id).unwrap(), None);
            assert_eq!(s.app_path(2).unwrap().as_deref(), Some("c:\\y.exe"));
        }
        let s = Store::open(&path).unwrap();
        s.set_app_path(1, "C:\\x.exe", "New X").unwrap();
        assert_eq!(s.app_path(1).unwrap().as_deref(), Some("C:\\x.exe"));
        assert_eq!(s.app_info("k").unwrap().1, "New X");
        assert_eq!(s.app_path(99).unwrap(), None);
    }

    #[test]
    fn buckets_also_count_each_app() {
        let (s, chrome, game) = store_with_apps();
        session(&s, chrome, 50, 150);
        session(&s, game, 150, 180);
        let buckets = s.buckets(&[0, 100, 200]).unwrap();
        assert_eq!(buckets[0].by_app, BTreeMap::from([(chrome, 50)]));
        assert_eq!(buckets[1].by_app, BTreeMap::from([(chrome, 50), (game, 30)]));
    }

    #[test]
    fn a_hidden_app_is_left_out_but_kept() {
        let (s, chrome, game) = store_with_apps();
        session(&s, chrome, 0, 100);
        session(&s, game, 100, 150);
        s.add_background("2026-12-26", &[(chrome, 60)]).unwrap();
        s.set_hidden(chrome, true).unwrap();
        let ids = |s: &Store| -> Vec<i64> {
            s.usage_by_app(0, 200).unwrap().iter().map(|a| a.app_id).collect()
        };
        assert_eq!(ids(&s), [game]);
        assert_eq!(s.buckets(&[0, 200]).unwrap()[0].by_app, BTreeMap::from([(game, 50)]));
        assert_eq!(s.sessions(0, 200).unwrap().len(), 1);
        assert_eq!(s.timeline(0, 200).unwrap().len(), 1);
        assert!(s.background_by_app("2026-12-26", "2026-12-26").unwrap().is_empty());
        // Still listed, so it can be shown again with all of its time.
        assert!(s.all_apps(0, 200).unwrap().iter().any(|a| a.app_id == chrome && a.hidden));
        assert_eq!(s.app_spans(chrome, 0, 200).unwrap(), [(0, 100)]);
        s.set_hidden(chrome, false).unwrap();
        assert_eq!(ids(&s), [chrome, game]);
    }

    #[test]
    fn the_timeline_joins_short_gaps_in_the_same_app() {
        let (s, chrome, game) = store_with_apps();
        session(&s, chrome, 0, 100);
        session(&s, chrome, 160, 200); // 60 s later: the same segment
        session(&s, game, 200, 210);
        session(&s, chrome, 210, 300); // another app came between
        session(&s, chrome, 361, 400); // too long a gap
        let spans: Vec<_> =
            s.timeline(50, 390).unwrap().iter().map(|x| (x.app_id, x.start, x.end)).collect();
        assert_eq!(
            spans,
            [(chrome, 50, 200), (game, 200, 210), (chrome, 210, 300), (chrome, 361, 390)]
        );
    }

    #[test]
    fn the_longest_stretch_ends_at_a_break() {
        let (s, chrome, game) = store_with_apps();
        assert_eq!(s.longest_stretch(0, 9000, 300).unwrap(), 0);
        session(&s, chrome, 100, 700); // 600 s, then a short gap that is not a break
        session(&s, game, 800, 1000); // 200 s, then a break of exactly 300 s
        session(&s, chrome, 1300, 2000); // 700 s
        assert_eq!(s.longest_stretch(0, 9000, 300).unwrap(), 800);
        assert_eq!(s.longest_stretch(650, 9000, 300).unwrap(), 700); // clipped to the range
    }

    #[test]
    fn file_database_persists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite3");
        {
            let s = Store::open(&path).unwrap();
            let id = s.add_app("k", "p", "x.exe", "X", 0).unwrap();
            session(&s, id, 0, 30);
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.usage_by_app(0, 100).unwrap()[0].seconds, 30);
    }
}
