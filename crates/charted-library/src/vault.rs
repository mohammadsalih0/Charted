//! Encryption at rest, for the app lock. The database uses SQLCipher and each
//! file is sealed with AES-256-GCM, both under one 32-byte key that the
//! platform keeps safe.

use crate::files::secure_remove_dir;
use crate::{Error, Result};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use rusqlite::Connection;
use std::fs;
use std::io;
use std::path::Path;

pub type Key = [u8; 32];

const MAGIC: &[u8] = b"CHv1";
const WORK: &str = ".convert";
/// Written once the converted copy is complete: the point of no return.
const READY: &str = "READY";

pub(crate) fn unreadable() -> Error {
    io::Error::new(io::ErrorKind::InvalidData, "wrong key or damaged file").into()
}

/// SQLCipher's form for a raw key, which skips password stretching.
pub(crate) fn sql_key(key: &Key) -> String {
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    format!("x'{hex}'")
}

pub(crate) fn seal(key: &Key, plain: &[u8]) -> Result<Vec<u8>> {
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).map_err(|_| io::Error::other("no random numbers"))?;
    let sealed = Aes256Gcm::new(key.into())
        .encrypt(Nonce::from_slice(&nonce), plain)
        .map_err(|_| unreadable())?;
    Ok([MAGIC, &nonce, &sealed].concat())
}

pub(crate) fn unseal(key: &Key, bytes: &[u8]) -> Result<Vec<u8>> {
    let rest = bytes.strip_prefix(MAGIC).filter(|r| r.len() > 12).ok_or_else(unreadable)?;
    let (nonce, sealed) = rest.split_at(12);
    Aes256Gcm::new(key.into())
        .decrypt(Nonce::from_slice(nonce), sealed)
        .map_err(|_| unreadable())
}

/// Whether the library on disk is locked. Asking the file itself means no
/// separate setting can disagree with it, even after an interruption.
pub fn is_encrypted(root: &Path) -> Result<bool> {
    recover(root)?;
    match fs::read(root.join("library.db")) {
        Ok(bytes) => Ok(!bytes.is_empty() && !bytes.starts_with(b"SQLite format 3\0")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Turns encryption on (`None` to a key), off, or changes the key. No
/// [`crate::Library`] may be open on `root` meanwhile.
///
/// A complete converted copy is made first, so an interruption leaves either
/// the old library or the new one, never a mixture.
pub fn convert(root: &Path, from: Option<Key>, to: Option<Key>) -> Result<()> {
    recover(root)?;
    let work = root.join(WORK);
    fs::create_dir_all(&work)?;
    let built = build(root, &work, from, to);
    if let Err(e) = built {
        let _ = secure_remove_dir(&work);
        return Err(e);
    }
    fs::File::create(work.join(READY))?.sync_all()?;
    recover(root)
}

fn build(root: &Path, work: &Path, from: Option<Key>, to: Option<Key>) -> Result<()> {
    let conn = Connection::open(root.join("library.db"))?;
    if let Some(key) = &from {
        conn.pragma_update(None, "key", sql_key(key))?;
    }
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let target = work.join("library.db");
    let target = target.to_str().ok_or_else(unreadable)?;
    let key = to.as_ref().map(sql_key).unwrap_or_default();
    conn.execute("ATTACH DATABASE ?1 AS target KEY ?2", [target, &key])?;
    conn.query_row("SELECT sqlcipher_export('target')", [], |_| Ok(()))?;
    conn.pragma_update(Some(rusqlite::DatabaseName::Attached("target")), "user_version", version)?;
    conn.execute("DETACH DATABASE target", [])?;
    copy(&root.join("scans"), &work.join("scans"), from, to)
}

fn copy(from_dir: &Path, to_dir: &Path, from: Option<Key>, to: Option<Key>) -> Result<()> {
    fs::create_dir_all(to_dir)?;
    for entry in fs::read_dir(from_dir)? {
        let entry = entry?;
        let target = to_dir.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target, from, to)?;
            continue;
        }
        // Left over from an interrupted write.
        if entry.path().extension().is_some_and(|e| e == "tmp-write") {
            continue;
        }
        let mut bytes = fs::read(entry.path())?;
        if let Some(key) = &from {
            bytes = unseal(key, &bytes)?;
        }
        if let Some(key) = &to {
            bytes = seal(key, &bytes)?;
        }
        crate::files::write_atomic(&target, &bytes)?;
    }
    Ok(())
}

/// Finishes a conversion that reached `READY`, or throws away one that did not.
pub(crate) fn recover(root: &Path) -> Result<()> {
    let work = root.join(WORK);
    if !work.exists() {
        return Ok(());
    }
    if work.join(READY).exists() {
        if work.join("library.db").exists() {
            for name in ["library.db", "library.db-wal", "library.db-shm"] {
                let _ = fs::remove_file(root.join(name));
            }
            fs::rename(work.join("library.db"), root.join("library.db"))?;
        }
        if work.join("scans").exists() {
            secure_remove_dir(&root.join("scans"))?;
            fs::rename(work.join("scans"), root.join("scans"))?;
        }
    }
    secure_remove_dir(&work)
}
