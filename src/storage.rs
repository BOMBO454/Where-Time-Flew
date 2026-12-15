use crate::core::{Session, Settings};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use uuid::Uuid;

pub struct Store {
    db: Connection,
    device: String,
    pub settings: Settings,
    pub paused: i64,
}

impl Store {
    pub fn reader(path: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.execute_batch("PRAGMA query_only=ON; BEGIN;")?;
        let settings = Self::load_settings(&db)?;
        Ok(Self {
            db,
            settings,
            device: String::new(),
            paused: 0,
        })
    }

    fn load_settings(db: &Connection) -> Result<Settings> {
        let value = db
            .query_row("SELECT value FROM meta WHERE key='settings'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        Ok(value
            .map(|s| serde_json::from_str(&s))
            .transpose()?
            .unwrap_or_default())
    }

    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
            PRAGMA synchronous=NORMAL;
            PRAGMA cache_size=-512;
            BEGIN;
            CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS apps(source TEXT PRIMARY KEY, path TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS sessions(
                id TEXT PRIMARY KEY, device TEXT NOT NULL, source TEXT NOT NULL,
                start INTEGER NOT NULL, end INTEGER NOT NULL, idle INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS session_end ON sessions(end);
            PRAGMA user_version=1;
            COMMIT;",
        )?;
        let get = |key: &str| {
            db.query_row("SELECT value FROM meta WHERE key=?", [key], |r| {
                r.get::<_, String>(0)
            })
            .optional()
        };
        let device = get("device")?.unwrap_or_else(|| Uuid::new_v4().to_string());
        db.execute("INSERT OR IGNORE INTO meta VALUES('device',?)", [&device])?;
        let settings = Self::load_settings(&db)?;
        let paused = get("paused")?.and_then(|s| s.parse().ok()).unwrap_or(0);
        Ok(Self {
            db,
            device,
            settings,
            paused,
        })
    }

    pub fn remember_app(&self, source: &str, path: &str) {
        // Icon metadata is optional. A failed lookup must never interrupt tracking.
        let _ = self.db.execute(
            "INSERT INTO apps VALUES(?,?) ON CONFLICT(source)
            DO UPDATE SET path=excluded.path WHERE path<>excluded.path",
            params![source, path],
        );
    }

    pub fn configure(&mut self, settings: Settings) -> Result<()> {
        ensure!(
            settings.valid(),
            "Проверьте название категории и порог простоя"
        );
        self.db.execute(
            "INSERT OR REPLACE INTO meta VALUES('settings',?)",
            [serde_json::to_string(&settings)?],
        )?;
        self.settings = settings;
        Ok(())
    }

    pub fn pause(&mut self, until: i64) -> Result<()> {
        self.db
            .execute("INSERT OR REPLACE INTO meta VALUES('paused',?)", [until])?;
        self.paused = until;
        Ok(())
    }

    pub fn save(&self, s: &Session) -> Result<()> {
        if s.end > s.start {
            self.db.execute(
                "INSERT INTO sessions VALUES(?,?,?,?,?,?)
                ON CONFLICT(id) DO UPDATE SET end=excluded.end",
                params![s.id, self.device, s.key, s.start, s.end, s.idle],
            )?;
        }
        Ok(())
    }

    // When the threshold expires, retroactively split at the last actual input.
    pub fn mark_idle(&mut self, since: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO sessions
            SELECT lower(hex(randomblob(16))),device,source,?1,end,1
            FROM sessions WHERE start<?1 AND end>?1 AND idle=0 AND device=?2",
            params![since, self.device],
        )?;
        tx.execute(
            "UPDATE sessions SET end=?1 WHERE start<?1 AND end>?1 AND idle=0 AND device=?2",
            params![since, self.device],
        )?;
        tx.execute(
            "UPDATE sessions SET idle=1 WHERE start>=?1 AND end>?1 AND idle=0 AND device=?2",
            params![since, self.device],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn change(&mut self, id: &str, key: Option<&str>, from: i64, to: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        // A report may display only one side of a session spanning midnight.
        // Preserve the rest even when deleting or restoring the visible part.
        let (start, end): (i64, i64) =
            tx.query_row("SELECT start,end FROM sessions WHERE id=?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        ensure!(
            start < to && end > from && from < to,
            "Интервал вне выбранного периода"
        );
        for (left, right) in [(start, from), (to, end)] {
            if left < right {
                tx.execute(
                    "INSERT INTO sessions SELECT ?,device,source,?,?,idle FROM sessions WHERE id=?",
                    params![Uuid::new_v4().to_string(), left, right, id],
                )?;
            }
        }
        if let Some(source) = key {
            ensure!(
                source.starts_with("app:") || source.starts_with("site:"),
                "Некорректный источник"
            );
            tx.execute(
                "UPDATE sessions SET source=?,start=?,end=?,idle=0 WHERE id=?",
                params![source, start.max(from), end.min(to), id],
            )?;
        } else {
            tx.execute("DELETE FROM sessions WHERE id=?", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn sources(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .db
            .prepare("SELECT DISTINCT source FROM sessions ORDER BY source")?;
        Ok(stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn clear(&self) -> Result<()> {
        self.db
              .execute_batch("BEGIN; DELETE FROM sessions; DELETE FROM apps; COMMIT; PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    pub fn sessions(&self, from: i64, to: i64) -> Result<Vec<Session>> {
        let mut stmt = self.db.prepare(
            "SELECT id,source,max(start,?1),min(end,?2),idle
            FROM sessions WHERE end>?1 AND start<?2 ORDER BY start DESC,id DESC",
        )?;
        Ok(stmt
            .query_map(params![from, to], |r| {
                Ok(Session {
                    id: r.get(0)?,
                    key: r.get(1)?,
                    start: r.get(2)?,
                    end: r.get(3)?,
                    idle: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn totals(&self, from: i64, to: i64) -> Result<(i64, i64)> {
        let mut stmt = self.db.prepare(
            "SELECT source,sum(min(end,?2)-max(start,?1)) FROM sessions
            WHERE end>?1 AND start<?2 AND idle=0 GROUP BY source",
        )?;
        let mut rows = stmt.query(params![from, to])?;
        let (mut total, mut useful) = (0, 0);
        while let Some(row) = rows.next()? {
            let ms: i64 = row.get(1)?;
            total += ms;
            if self.settings.productive(&row.get::<_, String>(0)?) {
                useful += ms
            }
        }
        Ok((total, useful))
    }
}
