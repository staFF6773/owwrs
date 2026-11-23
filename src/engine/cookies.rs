use std::cell::{Cell, RefCell};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Context, Result, anyhow, bail};
use gtk4::glib;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use webkit6::soup;
use zeroize::{Zeroize, Zeroizing};

use crate::config::CookieMode;

const MAGIC: &[u8; 4] = b"OWCK";
const VERSION: u8 = 1;
const NONCE_LEN: usize = 12;
const HEADER_LEN: usize = MAGIC.len() + 1 + NONCE_LEN;
const KEY_FILE: &str = "cookie.key";
const SNAPSHOT_FILE: &str = "cookies.enc";
const LEGACY_FILE: &str = "cookies.sqlite";
const SAVE_DELAY_SECS: u32 = 1;

type CookieKey = Zeroizing<[u8; 32]>;
type Done = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CookieRecord {
    name: String,
    value: String,
    domain: String,
    path: String,
    expires: i64,
    secure: bool,
    http_only: bool,
    same_site: i32,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    cookies: Vec<CookieRecord>,
}

/// Guarda las cookies en un archivo cifrado. WebKit no permite cifrar su
/// SQLite, así que la sesión mantiene las cookies en memoria y este guardián
/// las vuelca a disco con AES-256-GCM.
pub struct CookieVault {
    snapshot: PathBuf,
    key: Option<CookieKey>,
    enabled: Cell<bool>,
    manager: RefCell<Option<webkit6::CookieManager>>,
    pending: RefCell<Vec<CookieRecord>>,
    restoring: Cell<bool>,
    clearing: Cell<bool>,
    saving: Cell<bool>,
    dirty: Cell<bool>,
    timer: Cell<bool>,
}

impl CookieVault {
    pub fn open(data_dir: &Path, mode: CookieMode) -> Rc<Self> {
        let snapshot = data_dir.join(SNAPSHOT_FILE);
        let legacy = data_dir.join(LEGACY_FILE);
        let mut enabled = mode == CookieMode::Persistent;
        let mut key = None;

        if enabled {
            match load_key(&data_dir.join(KEY_FILE)) {
                Ok(loaded) => key = Some(loaded),
                Err(error) => {
                    warn!("clave de cookies no disponible; cookies solo en esta sesión: {error:#}");
                    enabled = false;
                }
            }
        }

        if legacy.exists() {
            secure_file(&legacy);
        }

        let records = if enabled {
            match load_records(&snapshot, &legacy, key.as_ref()) {
                Ok(records) => records,
                Err(error) => {
                    warn!("no se pudieron cargar las cookies cifradas: {error:#}");
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        if mode != CookieMode::Persistent {
            remove_snapshot_files(&snapshot);
        }
        remove_legacy_files(&legacy);

        Rc::new(Self {
            snapshot,
            key,
            enabled: Cell::new(enabled),
            manager: RefCell::new(None),
            pending: RefCell::new(records),
            restoring: Cell::new(false),
            clearing: Cell::new(false),
            saving: Cell::new(false),
            dirty: Cell::new(false),
            timer: Cell::new(false),
        })
    }

    pub fn attach(self: &Rc<Self>, manager: &webkit6::CookieManager) {
        *self.manager.borrow_mut() = Some(manager.clone());
        let weak = Rc::downgrade(self);
        manager.connect_changed(move |_| {
            if let Some(vault) = weak.upgrade() {
                vault.on_changed();
            }
        });
    }

    pub fn set_enabled(self: &Rc<Self>, enabled: bool) {
        if enabled && self.key.is_none() {
            warn!("no hay clave para guardar cookies cifradas");
            self.enabled.set(false);
            return;
        }
        if self.enabled.replace(enabled) == enabled {
            return;
        }
        if enabled {
            self.dirty.set(true);
            self.schedule_save();
        } else {
            self.dirty.set(false);
        }
    }

    pub fn restore(self: &Rc<Self>, done: impl FnOnce() + 'static) {
        let done: Done = Rc::new(RefCell::new(Some(Box::new(done))));
        let records = std::mem::take(&mut *self.pending.borrow_mut());

        let Some(manager) = self.manager.borrow().clone() else {
            finish_done(&done);
            return;
        };
        let cookies: Vec<soup::Cookie> =
            records.iter().filter_map(CookieRecord::to_cookie).collect();
        if cookies.is_empty() {
            finish_done(&done);
            return;
        }
        info!("restaurando {} cookies cifradas", cookies.len());

        self.restoring.set(true);
        let remaining = Rc::new(Cell::new(cookies.len()));
        for cookie in cookies {
            let remaining = Rc::clone(&remaining);
            let done = Rc::clone(&done);
            let weak = Rc::downgrade(self);
            manager.add_cookie(&cookie, None::<&gtk4::gio::Cancellable>, move |result| {
                if let Err(error) = result {
                    warn!("no se pudo restaurar una cookie: {error}");
                }
                let left = remaining.get().saturating_sub(1);
                remaining.set(left);
                if left == 0 {
                    if let Some(vault) = weak.upgrade() {
                        vault.restoring.set(false);
                    }
                    finish_done(&done);
                }
            });
        }
    }

    pub fn clear(self: &Rc<Self>, done: impl FnOnce() + 'static) {
        let done: Done = Rc::new(RefCell::new(Some(Box::new(done))));
        self.clearing.set(true);
        self.dirty.set(false);

        let Some(manager) = self.manager.borrow().clone() else {
            finish_clear(self, &done);
            return;
        };

        let manager_for_delete = manager.clone();
        let weak = Rc::downgrade(self);
        let done = Rc::clone(&done);
        manager.all_cookies(None::<&gtk4::gio::Cancellable>, move |result| {
            let Some(vault) = weak.upgrade() else {
                return;
            };
            let cookies = match result {
                Ok(cookies) => cookies,
                Err(error) => {
                    warn!("no se pudieron leer las cookies para borrarlas: {error}");
                    Vec::new()
                }
            };
            if cookies.is_empty() {
                finish_clear(&vault, &done);
                return;
            }

            let total = cookies.len();
            let remaining = Rc::new(Cell::new(total));
            for cookie in cookies {
                let remaining = Rc::clone(&remaining);
                let done = Rc::clone(&done);
                let weak = Rc::downgrade(&vault);
                manager_for_delete.delete_cookie(
                    &cookie,
                    None::<&gtk4::gio::Cancellable>,
                    move |result| {
                        if let Err(error) = result {
                            warn!("no se pudo borrar una cookie: {error}");
                        }
                        let left = remaining.get().saturating_sub(1);
                        remaining.set(left);
                        if left == 0
                            && let Some(vault) = weak.upgrade()
                        {
                            finish_clear(&vault, &done);
                        }
                    },
                );
            }
        });
    }

    fn on_changed(self: &Rc<Self>) {
        if !self.enabled.get() || self.restoring.get() || self.clearing.get() {
            return;
        }
        self.dirty.set(true);
        self.schedule_save();
    }

    fn schedule_save(self: &Rc<Self>) {
        if self.timer.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local(SAVE_DELAY_SECS, move || {
            let Some(vault) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            vault.timer.set(false);
            vault.save_now();
            glib::ControlFlow::Break
        });
    }

    fn save_now(self: &Rc<Self>) {
        if !self.enabled.get() {
            return;
        }
        if self.saving.get() {
            self.dirty.set(true);
            return;
        }
        let Some(manager) = self.manager.borrow().clone() else {
            return;
        };

        self.saving.set(true);
        self.dirty.set(false);
        let weak = Rc::downgrade(self);
        manager.all_cookies(None::<&gtk4::gio::Cancellable>, move |result| {
            let Some(vault) = weak.upgrade() else {
                return;
            };
            vault.saving.set(false);

            match result {
                Ok(cookies) => {
                    let records = cookies
                        .into_iter()
                        .filter_map(|mut cookie| CookieRecord::from_cookie(&mut cookie))
                        .collect::<Vec<_>>();
                    if let Err(error) = vault.write_snapshot(&records) {
                        warn!("no se pudieron guardar las cookies cifradas: {error:#}");
                    }
                }
                Err(error) => warn!("no se pudieron leer las cookies: {error}"),
            }

            if vault.dirty.get() {
                vault.dirty.set(false);
                vault.schedule_save();
            }
        });
    }

    fn write_snapshot(&self, records: &[CookieRecord]) -> Result<()> {
        let key = self
            .key
            .as_ref()
            .context("no hay clave para cifrar las cookies")?;
        let data = encrypt_snapshot(records, key)?;
        write_private(&self.snapshot, &data)
    }
}

fn finish_clear(vault: &Rc<CookieVault>, done: &Done) {
    vault.clearing.set(false);
    vault.dirty.set(false);
    remove_snapshot_files(&vault.snapshot);
    remove_legacy_files(&vault.snapshot.with_file_name(LEGACY_FILE));
    finish_done(done);
}

fn finish_done(done: &Done) {
    if let Some(callback) = done.borrow_mut().take() {
        callback();
    }
}

impl CookieRecord {
    fn from_cookie(cookie: &mut soup::Cookie) -> Option<Self> {
        let expires = cookie.expires()?.to_unix();
        if expires <= unix_now() {
            return None;
        }
        let name = cookie.name()?.to_string();
        if name.is_empty() {
            return None;
        }
        let domain = cookie.domain()?.to_string();
        if domain.is_empty() {
            return None;
        }

        Some(Self {
            name,
            value: cookie.value().unwrap_or_default().to_string(),
            domain,
            path: cookie.path().unwrap_or_else(|| "/".into()).to_string(),
            expires,
            secure: cookie.is_secure(),
            http_only: cookie.is_http_only(),
            same_site: same_site_to_i32(cookie.same_site_policy()),
        })
    }

    fn to_cookie(&self) -> Option<soup::Cookie> {
        let now = unix_now();
        if self.expires <= now {
            return None;
        }
        let max_age = (self.expires - now).min(i32::MAX as i64) as i32;
        let mut cookie =
            soup::Cookie::new(&self.name, &self.value, &self.domain, &self.path, max_age);
        cookie.set_secure(self.secure);
        cookie.set_http_only(self.http_only);
        cookie.set_same_site_policy(same_site_from_i32(self.same_site));
        if let Ok(expires) = glib::DateTime::from_unix_utc(self.expires) {
            cookie.set_expires(&expires);
        }
        Some(cookie)
    }
}

fn same_site_to_i32(policy: soup::SameSitePolicy) -> i32 {
    match policy {
        soup::SameSitePolicy::None => 0,
        soup::SameSitePolicy::Lax => 1,
        soup::SameSitePolicy::Strict => 2,
        _ => 0,
    }
}

fn same_site_from_i32(value: i32) -> soup::SameSitePolicy {
    match value {
        1 => soup::SameSitePolicy::Lax,
        2 => soup::SameSitePolicy::Strict,
        _ => soup::SameSitePolicy::None,
    }
}

fn load_records(
    snapshot: &Path,
    legacy: &Path,
    key: Option<&CookieKey>,
) -> Result<Vec<CookieRecord>> {
    let key = key.context("no hay clave para descifrar las cookies")?;

    if snapshot.exists() {
        secure_file(snapshot);
        match fs::read(snapshot)
            .context("no se pudo leer el archivo de cookies")
            .and_then(|data| decrypt_snapshot(&data, key))
        {
            Ok(records) => {
                remove_legacy_files(legacy);
                return Ok(records);
            }
            Err(error) => {
                warn!("archivo de cookies cifrado inválido: {error:#}");
                rename_corrupt(snapshot);
            }
        }
    }

    if legacy.exists() {
        secure_file(legacy);
        let records = migrate_legacy(legacy)?;
        match encrypt_snapshot(&records, key).and_then(|data| write_private(snapshot, &data)) {
            Ok(()) => remove_legacy_files(legacy),
            Err(error) => warn!("no se pudo migrar cookies.sqlite: {error:#}"),
        }
        return Ok(records);
    }

    Ok(Vec::new())
}

fn migrate_legacy(path: &Path) -> Result<Vec<CookieRecord>> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| format!("no se pudo abrir {}", path.display()))?;

    let mut statement = conn.prepare(
        "SELECT name, value, host, path, expiry, isSecure, isHttpOnly, sameSite
         FROM moz_cookies",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, i64>(4)?,
            row.get::<_, i64>(5)?,
            row.get::<_, i64>(6)?,
            row.get::<_, Option<i64>>(7)?,
        ))
    })?;

    let now = unix_now();
    let mut records = Vec::new();
    for row in rows {
        let (name, value, host, path, expiry, secure, http_only, same_site) = row?;
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            continue;
        };
        let Some(domain) = host.filter(|host| !host.is_empty()) else {
            continue;
        };
        if expiry <= now {
            continue;
        }
        records.push(CookieRecord {
            name,
            value: value.unwrap_or_default(),
            domain,
            path: path
                .filter(|path| path.starts_with('/'))
                .unwrap_or_else(|| "/".to_string()),
            expires: expiry,
            secure: secure != 0,
            http_only: http_only != 0,
            same_site: same_site.unwrap_or(0).clamp(0, 2) as i32,
        });
    }

    Ok(records)
}

fn load_key(path: &Path) -> Result<CookieKey> {
    if path.exists() {
        secure_file(path);
        let data = fs::read(path).with_context(|| format!("no se pudo leer {}", path.display()))?;
        if data.len() != 32 {
            bail!("{} no tiene 32 bytes", path.display());
        }
        let mut key = Zeroizing::new([0_u8; 32]);
        key.copy_from_slice(&data);
        return Ok(key);
    }

    let generated = Aes256Gcm::generate_key(&mut OsRng);
    let mut key = [0_u8; 32];
    key.copy_from_slice(&generated);
    write_private(path, &key).with_context(|| format!("no se pudo crear {}", path.display()))?;
    Ok(Zeroizing::new(key))
}

fn encrypt_snapshot(records: &[CookieRecord], key: &CookieKey) -> Result<Vec<u8>> {
    let mut plaintext = serde_json::to_vec(&Snapshot {
        cookies: records.to_vec(),
    })
    .context("no se pudieron serializar las cookies")?;
    let cipher =
        Aes256Gcm::new_from_slice(&key[..]).map_err(|_| anyhow!("longitud de clave inválida"))?;
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ciphertext = cipher
        .encrypt(&nonce, plaintext.as_slice())
        .map_err(|_| anyhow!("no se pudieron cifrar las cookies"))?;
    plaintext.zeroize();

    let mut data = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    data.extend_from_slice(MAGIC);
    data.push(VERSION);
    data.extend_from_slice(&nonce);
    data.extend_from_slice(&ciphertext);
    Ok(data)
}

fn decrypt_snapshot(data: &[u8], key: &CookieKey) -> Result<Vec<CookieRecord>> {
    if data.len() < HEADER_LEN || &data[..MAGIC.len()] != MAGIC {
        bail!("archivo de cookies sin cabecera válida");
    }
    if data[MAGIC.len()] != VERSION {
        bail!("versión de cookies no soportada");
    }

    let nonce = Nonce::from_slice(&data[MAGIC.len() + 1..HEADER_LEN]);
    let cipher =
        Aes256Gcm::new_from_slice(&key[..]).map_err(|_| anyhow!("longitud de clave inválida"))?;
    let mut plaintext = cipher
        .decrypt(nonce, &data[HEADER_LEN..])
        .map_err(|_| anyhow!("no se pudieron descifrar las cookies"))?;
    let parsed = serde_json::from_slice::<Snapshot>(&plaintext).context("cookies corruptas");
    plaintext.zeroize();
    Ok(parsed?.cookies)
}

pub fn secure_directory(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("no se pudo crear {}", path.display()))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .with_context(|| format!("no se pudieron ajustar los permisos de {}", path.display()))
}

fn secure_file(path: &Path) {
    if path.exists()
        && let Err(error) = fs::set_permissions(path, fs::Permissions::from_mode(0o600))
    {
        warn!(
            "no se pudieron ajustar los permisos de {}: {error}",
            path.display()
        );
    }
}

fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("el archivo de cookies no tiene directorio")?;
    secure_directory(parent)?;

    let tmp = path.with_extension("enc.tmp");
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .with_context(|| format!("no se pudo crear {}", tmp.display()))?;
    file.write_all(data)
        .with_context(|| format!("no se pudo escribir {}", tmp.display()))?;
    file.sync_all()?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(&tmp, path)?;
    if let Ok(directory) = File::open(parent) {
        let _ = directory.sync_all();
    }
    Ok(())
}

fn remove_snapshot_files(snapshot: &Path) {
    let tmp = snapshot.with_extension("enc.tmp");
    let key = snapshot.with_file_name(KEY_FILE);
    for path in [snapshot.to_path_buf(), tmp, key] {
        match fs::remove_file(&path) {
            Ok(()) => info!("cookies eliminadas de {}", path.display()),
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                warn!("no se pudo borrar {}: {error}", path.display());
            }
            Err(_) => {}
        }
    }
}

fn remove_legacy_files(legacy: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let mut path = legacy.as_os_str().to_os_string();
        path.push(suffix);
        let path = PathBuf::from(path);
        match fs::remove_file(&path) {
            Ok(()) => info!("cookies en claro eliminadas de {}", path.display()),
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                warn!("no se pudo borrar {}: {error}", path.display());
            }
            Err(_) => {}
        }
    }
}

fn rename_corrupt(path: &Path) {
    let timestamp = unix_now();
    let corrupt = path.with_extension(format!("enc.corrupt-{timestamp}"));
    match fs::rename(path, &corrupt) {
        Ok(()) => warn!("archivo de cookies corrupto movido a {}", corrupt.display()),
        Err(error) => warn!("no se pudo apartar {}: {error}", path.display()),
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("owwrs-{name}-{}-{nanos}", std::process::id()))
    }

    fn record(name: &str) -> CookieRecord {
        CookieRecord {
            name: name.to_string(),
            value: format!("{name}-value"),
            domain: ".example.com".to_string(),
            path: "/".to_string(),
            expires: unix_now() + 3600,
            secure: true,
            http_only: true,
            same_site: 1,
        }
    }

    #[test]
    fn creates_and_reloads_the_key_file() {
        let dir = temp_path("key");
        let path = dir.join(KEY_FILE);

        let created = load_key(&path).expect("clave creada");
        let mode = fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(fs::read(&path).expect("clave en disco").len(), 32);

        let reloaded = load_key(&path).expect("clave releída");
        assert_eq!(created[..], reloaded[..]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_a_key_file_with_the_wrong_size() {
        let dir = temp_path("bad-key");
        fs::create_dir_all(&dir).expect("directorio");
        let path = dir.join(KEY_FILE);
        fs::write(&path, [0_u8; 16]).expect("clave corta");
        assert!(load_key(&path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn encrypts_and_decrypts_cookies() {
        let key = Zeroizing::new([7_u8; 32]);
        let records = vec![record("session"), record("other")];
        let data = encrypt_snapshot(&records, &key).expect("cifrado");
        assert_eq!(&data[..4], MAGIC);

        let decoded = decrypt_snapshot(&data, &key).expect("descifrado");
        assert_eq!(decoded, records);
        let text = String::from_utf8_lossy(&data);
        assert!(!text.contains("session-value"));
    }

    #[test]
    fn rejects_a_different_key() {
        let data =
            encrypt_snapshot(&[record("session")], &Zeroizing::new([1_u8; 32])).expect("cifrado");
        assert!(decrypt_snapshot(&data, &Zeroizing::new([2_u8; 32])).is_err());
    }

    fn create_legacy(path: &Path) {
        let now = unix_now();
        let conn = rusqlite::Connection::open(path).expect("sqlite");
        conn.execute_batch(&format!(
            "CREATE TABLE moz_cookies (
                id INTEGER PRIMARY KEY, name TEXT, value TEXT, host TEXT,
                path TEXT, expiry INTEGER, lastAccessed INTEGER,
                isSecure INTEGER, isHttpOnly INTEGER, sameSite INTEGER
             );
             INSERT INTO moz_cookies
                (name, value, host, path, expiry, isSecure, isHttpOnly, sameSite)
             VALUES
                ('sid', 'secret', '.example.com', '/', {}, 1, 1, 2),
                ('old', 'expired', 'example.com', '/', {}, 0, 0, 0),
                ('session', 'value', 'example.com', '/', 0, 0, 0, 1);",
            now + 3600,
            now - 1
        ))
        .expect("datos");
    }

    #[test]
    fn migrates_persistent_legacy_cookies() {
        let path = temp_path("cookies.sqlite");
        create_legacy(&path);

        let records = migrate_legacy(&path).expect("migración");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].name, "sid");
        assert_eq!(records[0].domain, ".example.com");
        assert!(records[0].secure);
        assert!(records[0].http_only);
        assert_eq!(records[0].same_site, 2);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn migrates_legacy_file_to_encrypted_snapshot() {
        let dir = temp_path("vault");
        fs::create_dir_all(&dir).expect("directorio");
        let legacy = dir.join(LEGACY_FILE);
        let snapshot = dir.join(SNAPSHOT_FILE);
        create_legacy(&legacy);
        let key = Zeroizing::new([3_u8; 32]);

        let records = load_records(&snapshot, &legacy, Some(&key)).expect("migración");
        assert_eq!(records.len(), 1);
        assert!(snapshot.exists());
        assert!(!legacy.exists());

        let data = fs::read(&snapshot).expect("snapshot");
        assert_eq!(decrypt_snapshot(&data, &key).expect("descifrado"), records);
        let mode = fs::metadata(&snapshot)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn secures_directories() {
        let path = temp_path("private-dir");
        secure_directory(&path).expect("directorio");
        let mode = fs::metadata(&path).expect("metadata").permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        let _ = fs::remove_dir_all(&path);
    }

    #[test]
    fn maps_same_site_values() {
        assert_eq!(
            same_site_from_i32(same_site_to_i32(soup::SameSitePolicy::Strict)),
            soup::SameSitePolicy::Strict
        );
        assert_eq!(
            same_site_from_i32(same_site_to_i32(soup::SameSitePolicy::Lax)),
            soup::SameSitePolicy::Lax
        );
        assert_eq!(same_site_from_i32(99), soup::SameSitePolicy::None);
    }
}
