//! Local Harness storage. File names never come from a client payload.
//! No write on a failed read. Python and Rust use the same flock paths/order.
use crate::contract::*;
use serde_json::Value as V;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
const MAX_LINE: usize = 2 * 1024 * 1024;
const MAX_LEDGER: u64 = 128 * 1024 * 1024;
#[derive(Debug)]
pub struct Store {
    pub(crate) root: PathBuf,
    writable: bool,
}
pub(crate) const BRAIN: &str = "durable_state/whole_brain";
pub(crate) const DATA: &str = "durable_state/whole_brain/candidates.jsonl";
pub(crate) const HISTORY: &str = "durable_state/whole_brain/transitions.jsonl";
pub(crate) const LOCK: &str = "durable_state/whole_brain/.whole-brain.lock";
pub(crate) const EVENTS: &str = "state/events.jsonl";
pub(crate) const USAGE: &str = "durable_state/memory_center/usage_feedback.jsonl";
pub(crate) const RETRIEVAL: &str = "durable_state/memory_center/retrieval_events.jsonl";
fn owned(m: &fs::Metadata) -> bool {
    // SAFETY: geteuid takes no arguments and does not mutate process state.
    m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o022 == 0
}
fn safe_dir(dir: &Path) -> Result<()> {
    let m = fs::symlink_metadata(dir).map_err(|_| "root unavailable")?;
    if !m.is_dir() || !owned(&m) || dir.canonicalize().ok().as_deref() != Some(dir) {
        return Err("unsafe directory");
    }
    Ok(())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp(u64, u64, u64, i64, i64, i64, i64);
fn stamp(m: &fs::Metadata) -> Result<Stamp> {
    if !m.is_file() || m.nlink() != 1 || !owned(m) {
        return Err("unsafe ledger");
    }
    Ok(Stamp(
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    ))
}
impl Store {
    pub fn read_only(root: &Path) -> Result<Self> {
        safe_dir(root)?;
        let result = Self {
            root: root.to_owned(),
            writable: false,
        };
        safe_dir(&result.root.join(BRAIN))?;
        Ok(result)
    }
    pub fn sandbox(root: &Path) -> Result<Self> {
        let mut db = Self::read_only(root)?;
        let tmp = std::env::temp_dir().canonicalize().map_err(|_| "tmp")?;
        if root.parent() != Some(tmp.as_path())
            || !root
                .file_name()
                .and_then(|v| v.to_str())
                .is_some_and(|n| n.starts_with("shushu-rust-test-"))
            || fs::metadata(root).map_err(|_| "mode")?.mode() & 0o077 != 0
        {
            return Err("private fixture required");
        }
        db.writable = true;
        Ok(db)
    }
    pub(crate) fn path(&self, name: &str) -> Result<PathBuf> {
        let p = self.root.join(name);
        if !p.starts_with(&self.root)
            || !Path::new(name)
                .components()
                .all(|x| matches!(x, std::path::Component::Normal(_)))
        {
            return Err("bad path");
        }
        safe_dir(p.parent().ok_or("parent")?)?;
        Ok(p)
    }
    pub(crate) fn version(&self, name: &str) -> Result<Option<Stamp>> {
        let path = self.path(name)?;
        match fs::symlink_metadata(&path) {
            Ok(m) => Ok(Some(stamp(&m)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            _ => Err("stat ledger"),
        }
    }
    pub(crate) fn open(&self, name: &str, append: bool, create: bool) -> Result<File> {
        if (append || create) && !self.writable {
            return Err("read-only mount");
        }
        let path = self.path(name)?;
        let f = OpenOptions::new()
            .read(true)
            .append(append)
            .create(create)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .mode(0o600)
            .open(&path)
            .map_err(|_| "open ledger")?;
        let fd = stamp(&f.metadata().map_err(|_| "stat")?)?;
        // The legacy opener chmods its already-private lock on every open.
        // That changes ctime without changing which inode is locked. Data
        // snapshots still compare the full stamps before and after reading.
        if self.version(name)?.map(|v| (v.0, v.1)) != Some((fd.0, fd.1)) {
            return Err("changed during open");
        }
        Ok(f)
    }
    pub(crate) fn lock(&self, name: &str) -> Result<File> {
        let f = self.open(name, self.writable, self.writable)?;
        let begin = std::time::Instant::now();
        loop {
            // Read-only replays share the ledger, but never overlap the writer.
            let acquired = if self.writable {
                f.try_lock()
            } else {
                f.try_lock_shared()
            };
            match acquired {
                Ok(()) => {
                    let fd = stamp(&f.metadata().map_err(|_| "stat lock")?)?;
                    if self.version(name)?.map(|v| (v.0, v.1)) != Some((fd.0, fd.1)) {
                        return Err("lock replaced");
                    }
                    return Ok(f);
                }
                Err(std::fs::TryLockError::WouldBlock) if begin.elapsed().as_millis() < 200 => {
                    std::thread::sleep(std::time::Duration::from_millis(2))
                }
                _ => return Err("ledger busy"),
            }
        }
    }
    pub(crate) fn load(&self, name: &str) -> Result<Vec<V>> {
        let mut rows = Vec::new();
        self.scan(name, |row| {
            rows.push(row);
            Ok(())
        })?;
        Ok(rows)
    }
    pub(crate) fn scan(&self, name: &str, mut take: impl FnMut(V) -> Result<()>) -> Result<()> {
        let Some(before) = self.version(name)? else {
            return Err("missing ledger");
        };
        if before.2 > MAX_LEDGER {
            return Err("ledger exceeds bound");
        }
        let mut input = BufReader::new(self.open(name, false, false)?);
        let mut buf = Vec::new();
        let mut n = 0;
        loop {
            buf.clear();
            let len = input
                .by_ref()
                .take(MAX_LINE as u64 + 1)
                .read_until(b'\n', &mut buf)
                .map_err(|_| "read ledger")?;
            if len == 0 {
                break;
            }
            n += len as u64;
            if n > before.2 || len > MAX_LINE || buf.last() != Some(&b'\n') {
                return Err("incomplete ledger");
            }
            if buf.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let value: V = serde_json::from_slice(&buf).map_err(|_| "malformed ledger")?;
            if !value.is_object() {
                return Err("not a ledger record");
            }
            take(value)?;
        }
        if n != before.2 || self.version(name)? != Some(before) {
            return Err("snapshot drift");
        }
        Ok(())
    }
    pub(crate) fn append(&self, name: &str, record: &V) -> Result<()> {
        self.append_if(name, record, &[])
    }
    pub(crate) fn append_if(
        &self,
        name: &str,
        record: &V,
        expected: &[(&str, Option<Stamp>)],
    ) -> Result<()> {
        if !self.writable {
            return Err("read-only mount");
        }
        let (parent, file) = name.rsplit_once('/').ok_or("invalid append name")?;
        let _hold = self.lock(&format!("{parent}/.{file}.lock"))?;
        for (path, version) in expected {
            if version.is_none() || self.version(path)? != *version {
                return Err("domain revision conflict");
            }
        }
        let mut bytes = serde_json::to_vec(record).map_err(|_| "encode")?;
        bytes.push(b'\n');
        if !record.is_object() || bytes.len() > MAX_LINE {
            return Err("invalid record");
        }
        // Existing ledgers only. No silent initialization of lost files.
        let mut f = self.open(name, true, false)?;
        let prior = f.metadata().map_err(|_| "stat")?.len();
        if prior > 0 {
            let mut tail = [0];
            f.seek(SeekFrom::End(-1))
                .and_then(|_| f.read_exact(&mut tail))
                .map_err(|_| "tail")?;
            if tail[0] != b'\n' {
                return Err("incomplete tail");
            }
        }
        if !matches!(name, EVENTS | USAGE | RETRIEVAL) && prior + bytes.len() as u64 > MAX_LEDGER {
            return Err("ledger exceeds bound");
        }
        // Never truncate/repair even on a short write. An ambiguous write
        // requires inspection or a same-id readback, never a legacy retry.
        if f.write(&bytes).ok() != Some(bytes.len()) || f.sync_all().is_err() {
            return Err("commit uncertain");
        }
        f.seek(SeekFrom::Start(prior))
            .map_err(|_| "commit uncertain")?;
        let mut check = vec![0; bytes.len()];
        f.read_exact(&mut check).map_err(|_| "commit uncertain")?;
        let after = f
            .metadata()
            .ok()
            .and_then(|m| stamp(&m).ok())
            .ok_or("commit uncertain")?;
        if check != bytes
            || after.2 != prior + bytes.len() as u64
            || self.version(name).ok().flatten() != Some(after)
        {
            return Err("commit uncertain");
        }
        Ok(())
    }
    fn validate_usage(&self, record: &V) -> Result<()> {
        Self::check_usage(record, |id| self.retrieval(id))
    }
    /// Same validation on an authorized in-memory projection. No writes or lookups elsewhere.
    pub fn check_usage(record: &V, lookup: impl FnOnce(&str) -> Result<V>) -> Result<()> {
        use std::collections::HashSet;
        fn refs(a: &V, max: usize) -> Result<HashSet<&str>> {
            let items = a.as_array().ok_or("missing usage refs")?;
            let mut unique = HashSet::new();
            if items.len() > max
                || items.iter().any(|r| {
                    s(r).trim().is_empty() || s(r).chars().count() > 220 || !unique.insert(s(r))
                })
            {
                return Err("invalid usage refs");
            }
            Ok(unique)
        }
        let used = refs(&record["memory_ids"], 100)?;
        let inject = refs(&record["injected_memory_ids"], 100)?;
        if !used.is_subset(&inject) || s(&record["result_id"]).trim().is_empty() {
            return Err("usage not injected");
        }
        let id = record["retrieval_id"]
            .as_str()
            .ok_or("usage source required")?;
        if id.is_empty() {
            return if inject.is_empty() {
                Ok(())
            } else {
                Err("usage has no retrieval")
            };
        }
        let ev = lookup(id)?;
        let from = s(&ev["agent_id"]);
        let client = s(&record["agent_id"]);
        if from != client && !(from == "brain_provider" && client == "brain_worker") {
            return Err("usage source mismatch");
        }
        let found = refs(&ev["memory_ids"], 16384)?;
        if !inject.is_subset(&found) {
            return Err("injection not retrieved");
        }
        Ok(())
    }
    pub(crate) fn receipt(&self, record: &V) -> Result<()> {
        fn has_private_field(v: &V) -> bool {
            match v {
                V::Object(m) => m.iter().any(|(k, x)| {
                    matches!(
                        k.to_ascii_lowercase().as_str(),
                        "query" | "prompt" | "raw" | "transcript" | "raw_chat" | "credentials"
                    ) || has_private_field(x)
                }),
                V::Array(a) => a.iter().any(has_private_field),
                _ => false,
            }
        }
        let path = match s(&record["kind"]) {
            "retrieval" | "candidate_submission" => RETRIEVAL,
            "usage" | "feedback" => USAGE,
            _ => return Err("unsupported receipt"),
        };
        if s(&record["event_id"]).is_empty()
            || s(&record["agent_id"]).is_empty()
            || epoch(s(&record["created_at"])).is_none()
            || has_private_field(record)
            || record["kind"] == "candidate_submission" && record["review_status"] != "needs_review"
        {
            return Err("invalid memory receipt");
        }
        if record["kind"] == "usage" {
            self.validate_usage(record)?;
        }
        self.append(path, record)
    }
}
