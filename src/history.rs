use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rusqlite::{Connection, params};

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
}

pub struct HistoryStore {
    conn: Connection,
}

impl HistoryStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("no se pudo crear {}", parent.display()))?;
        }

        let conn = Connection::open(path)
            .with_context(|| format!("no se pudo abrir {}", path.display()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS history (
                 id INTEGER PRIMARY KEY,
                 url TEXT NOT NULL UNIQUE,
                 title TEXT NOT NULL DEFAULT '',
                 visit_count INTEGER NOT NULL DEFAULT 1,
                 last_visit INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_history_last_visit
                 ON history(last_visit DESC);",
        )
        .context("no se pudo inicializar la base de datos del historial")?;

        Ok(Self { conn })
    }

    pub fn record(&self, url: &str, title: &str) -> Result<()> {
        if !(url.starts_with("http://")
            || url.starts_with("https://")
            || url.starts_with("file://"))
        {
            return Ok(());
        }

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        self.conn.execute(
            "INSERT INTO history (url, title, visit_count, last_visit)
             VALUES (?1, ?2, 1, ?3)
             ON CONFLICT(url) DO UPDATE SET
                 title = CASE
                     WHEN excluded.title <> '' THEN excluded.title
                     ELSE history.title
                 END,
                 visit_count = history.visit_count + 1,
                 last_visit = excluded.last_visit",
            params![url, title, now],
        )?;

        Ok(())
    }

    pub fn recent(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        let mut statement = self
            .conn
            .prepare("SELECT url, title FROM history ORDER BY last_visit DESC LIMIT ?1")?;
        let rows = statement.query_map([limit as i64], |row| {
            Ok(HistoryEntry {
                url: row.get(0)?,
                title: row.get(1)?,
            })
        })?;

        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
