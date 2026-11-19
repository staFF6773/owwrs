use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rusqlite::{Connection, params};
use url::Url;

use crate::config::HistoryMode;

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
}

pub struct HistoryStore {
    conn: Connection,
    path: PathBuf,
    mode: HistoryMode,
}

impl HistoryStore {
    pub fn open(path: &Path, mode: HistoryMode) -> Result<Self> {
        let conn = match mode {
            HistoryMode::Persistent => open_persistent(path)?,
            HistoryMode::Session | HistoryMode::Disabled => open_in_memory()?,
        };
        init_schema(&conn)?;

        Ok(Self {
            conn,
            path: path.to_path_buf(),
            mode,
        })
    }

    pub fn mode(&self) -> HistoryMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: HistoryMode) -> Result<()> {
        if self.mode == mode {
            return Ok(());
        }

        let conn = match mode {
            HistoryMode::Persistent => open_persistent(&self.path)?,
            HistoryMode::Session | HistoryMode::Disabled => open_in_memory()?,
        };
        init_schema(&conn)?;

        self.conn = conn;
        self.mode = mode;
        Ok(())
    }

    pub fn record(&self, url: &str, title: &str) -> Result<()> {
        if self.mode == HistoryMode::Disabled {
            return Ok(());
        }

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

    /// Sitios http(s) más visitados, uno por dominio, para los mosaicos de la
    /// página de nueva pestaña.
    pub fn top_sites(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        let mut statement = self.conn.prepare(
            "SELECT url, title, visit_count FROM history
             WHERE url LIKE 'http://%' OR url LIKE 'https://%'
             ORDER BY visit_count DESC, last_visit DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;

        let mut sites: Vec<(String, HistoryEntry)> = Vec::new();
        for row in rows {
            let (url, title, _) = row?;
            let Some(host) = Url::parse(&url)
                .ok()
                .and_then(|parsed| parsed.host_str().map(str::to_string))
            else {
                continue;
            };
            if host.starts_with("127.") || host == "localhost" || host == "[::1]" {
                continue;
            }
            if sites.iter().any(|(seen, _)| *seen == host) {
                continue;
            }
            let title = if title.trim().is_empty() {
                host.clone()
            } else {
                title
            };
            sites.push((host, HistoryEntry { url, title }));
            if sites.len() == limit {
                break;
            }
        }

        Ok(sites.into_iter().map(|(_, entry)| entry).collect())
    }

    pub fn clear(&self) -> Result<()> {
        self.conn.execute_batch("DELETE FROM history;")?;

        if self.mode == HistoryMode::Persistent {
            self.conn
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        } else {
            self.clear_persistent()?;
        }

        Ok(())
    }

    fn clear_persistent(&self) -> Result<()> {
        if !self.path.exists() {
            return Ok(());
        }

        let conn = Connection::open(&self.path)
            .with_context(|| format!("no se pudo abrir {}", self.path.display()))?;
        conn.execute_batch("DELETE FROM history; PRAGMA wal_checkpoint(TRUNCATE);")
            .context("no se pudo borrar el historial guardado")?;
        Ok(())
    }
}

fn open_persistent(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("no se pudo crear {}", parent.display()))?;
    }

    Connection::open(path).with_context(|| format!("no se pudo abrir {}", path.display()))
}

fn open_in_memory() -> Result<Connection> {
    Connection::open_in_memory().context("no se pudo abrir el historial en memoria")
}

fn init_schema(conn: &Connection) -> Result<()> {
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
    .context("no se pudo inicializar la base de datos del historial")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("owwrs-history-{}-{name}.db", std::process::id()))
    }

    fn cleanup(path: &Path) {
        for suffix in ["", "-wal", "-shm"] {
            let candidate = PathBuf::from(format!("{}{suffix}", path.display()));
            let _ = std::fs::remove_file(candidate);
        }
    }

    #[test]
    fn session_history_can_be_cleared() {
        let path = temp_path("session");
        let store = HistoryStore::open(&path, HistoryMode::Session).expect("historial en memoria");

        store.record("https://example.com", "Ejemplo").unwrap();
        assert_eq!(store.recent(8).unwrap().len(), 1);

        store.clear().unwrap();
        assert!(store.recent(8).unwrap().is_empty());

        cleanup(&path);
    }

    #[test]
    fn disabled_history_does_not_record() {
        let path = temp_path("disabled");
        let store =
            HistoryStore::open(&path, HistoryMode::Disabled).expect("historial desactivado");

        store.record("https://example.com", "Ejemplo").unwrap();
        assert!(store.recent(8).unwrap().is_empty());

        cleanup(&path);
    }

    #[test]
    fn persistent_history_is_cleared_on_disk() {
        let path = temp_path("persistent");
        {
            let store =
                HistoryStore::open(&path, HistoryMode::Persistent).expect("historial persistente");
            store.record("https://example.com", "Ejemplo").unwrap();
            store.clear().unwrap();
            assert!(store.recent(8).unwrap().is_empty());
        }

        {
            let store =
                HistoryStore::open(&path, HistoryMode::Persistent).expect("historial persistente");
            assert!(store.recent(8).unwrap().is_empty());
        }

        cleanup(&path);
    }

    #[test]
    fn top_sites_lists_each_domain_once_by_visits() {
        let path = temp_path("top-sites");
        let store = HistoryStore::open(&path, HistoryMode::Session).expect("historial en memoria");

        for _ in 0..3 {
            store.record("https://example.com/a", "Ejemplo").unwrap();
        }
        store.record("https://example.com/b", "Otra").unwrap();
        store.record("https://ejemplo.net/", "Otro sitio").unwrap();
        store.record("https://old.example.org/", "").unwrap();

        let sites = store.top_sites(8).unwrap();
        let urls: Vec<&str> = sites.iter().map(|site| site.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://example.com/a",
                "https://ejemplo.net/",
                "https://old.example.org/",
            ]
        );
        assert_eq!(sites[2].title, "old.example.org");
        assert_eq!(store.top_sites(2).unwrap().len(), 2);
    }

    #[test]
    fn switching_to_session_starts_empty() {
        let path = temp_path("switch");
        let mut store =
            HistoryStore::open(&path, HistoryMode::Persistent).expect("historial persistente");
        store.record("https://example.com", "Ejemplo").unwrap();

        store.set_mode(HistoryMode::Session).unwrap();
        assert!(store.recent(8).unwrap().is_empty());

        store.set_mode(HistoryMode::Persistent).unwrap();
        assert_eq!(store.recent(8).unwrap().len(), 1);

        cleanup(&path);
    }
}
