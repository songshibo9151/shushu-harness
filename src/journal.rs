//! Append-only JSONL with a user-pinned, canonical, versioned checkpoint.
//! The trusted host owns the directory. File locks coordinate cooperating
//! writers. A local checksum alone does not detect a restored old journal.
use crate::{Event, Id, Machine, Result, Role, require};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::Path,
};

pub const ROOT: &str = "root";
pub const MAX_EVENT: usize = 64 * 1024;
const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_ROWS: usize = 50_000;

pub struct Journal {
    state: Machine,
    head: String,
    count: usize,
    bytes: u64,
}
impl Default for Journal {
    fn default() -> Self {
        Self {
            state: Machine::default(),
            head: ROOT.into(),
            count: 0,
            bytes: 0,
        }
    }
}
impl Journal {
    pub fn head(&self) -> &str {
        &self.head
    }
    pub fn state(&self) -> &Machine {
        &self.state
    }
    pub fn view(&self) -> Value {
        json!({"protocol":"shushu/v1","head":self.head,"state":self.state.view()})
    }
    pub fn check_head(&self, expected: &str) -> Result<()> {
        require(
            expected == self.head,
            "head mismatch: reload the trusted checkpoint",
        )
    }
    fn record(&mut self, via: Role, e: &Event, bytes: u64) -> Result<()> {
        require(
            self.bytes + bytes <= MAX_FILE && self.count < MAX_ROWS,
            "journal limit exceeded",
        )?;
        let canonical = serde_json::to_vec(e).map_err(|_| "cannot serialize")?;
        require(canonical.len() <= MAX_EVENT, "event too large")?;
        self.state.apply(via, e)?;
        let mut h = Sha256::new();
        h.update(b"shushu/v1\0");
        h.update(self.head.as_bytes());
        h.update(b"\0");
        h.update(canonical);
        self.head = format!("{:x}", h.finalize());
        self.count += 1;
        self.bytes += bytes;
        Ok(())
    }
    pub fn replay(reader: impl Read) -> Result<Self> {
        let mut journal = Self::default();
        let mut input = BufReader::new(reader);
        loop {
            let mut row = Vec::new();
            let n = (&mut input)
                .take(MAX_EVENT as u64 + 2)
                .read_until(b'\n', &mut row)
                .map_err(|_| "journal read failed")?;
            if n == 0 {
                break;
            }
            require(
                n <= MAX_EVENT + 1 && row.last() == Some(&b'\n'),
                "oversize or torn row",
            )?;
            let event: Event = serde_json::from_slice(&row).map_err(|_| "invalid event")?;
            journal.record(event.role, &event, n as u64)?;
        }
        Ok(journal)
    }
    /// A test or host that already authenticated the channel may build a
    /// transient in-memory journal without using the filesystem.
    pub fn step(&mut self, via: Role, expected: &str, e: &Event) -> Result<()> {
        self.check_head(expected)?;
        self.record(
            via,
            e,
            serde_json::to_vec(e).map_err(|_| "serialize")?.len() as u64 + 1,
        )
    }
}

fn check_path(path: &Path) -> Result<()> {
    require(path.file_name().is_some(), "journal file required")?;
    match path.symlink_metadata() {
        Ok(m) => require(m.file_type().is_file(), "regular journal required"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("cannot inspect journal"),
    }
}

fn locked(path: &Path, write: bool, create: bool) -> Result<File> {
    check_path(path)?;
    let mut opts = OpenOptions::new();
    opts.read(true).append(write).create(create);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let f = opts.open(path).map_err(|_| "cannot open journal")?;
    let meta = f.metadata().map_err(|_| "journal metadata unavailable")?;
    require(meta.is_file(), "regular journal required")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        require(meta.nlink() == 1, "linked journal refused")?;
        if write {
            require(
                meta.mode() & 0o077 == 0,
                "writer requires private journal permissions",
            )?;
        }
    }
    if write {
        f.try_lock().map_err(|_| "journal locked")?;
    } else {
        f.try_lock_shared().map_err(|_| "journal locked")?;
    }
    Ok(f)
}

pub fn load(path: &Path, expected: Option<&str>) -> Result<Journal> {
    let f = locked(path, false, false)?;
    let j = Journal::replay(f)?;
    if let Some(pin) = expected {
        j.check_head(pin)?;
    }
    Ok(j)
}

/// Commit after checking the head *under lock*. On any uncertain I/O result,
/// reload and reconcile with an independently stored checkpoint before retry.
pub fn append(path: &Path, via: Role, expected: &str, event: &Event) -> Result<Journal> {
    require(
        via == event.role && via == event.action.role(),
        "role mismatch",
    )?;
    let mut raw = serde_json::to_vec(event).map_err(|_| "serialize")?;
    require(raw.len() <= MAX_EVENT, "event too large")?;
    raw.push(b'\n');
    let mut file = locked(path, true, expected == ROOT)?;
    file.seek(SeekFrom::Start(0))
        .map_err(|_| "cannot seek journal")?;
    let mut journal = Journal::replay(&file)?;
    journal.step(via, expected, event)?;
    file.write_all(&raw)
        .and_then(|_| file.sync_all())
        .map_err(|_| "write uncertain: reconcile")?;
    #[cfg(unix)]
    if expected == ROOT {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        File::open(parent)
            .and_then(|dir| dir.sync_all())
            .map_err(|_| "directory sync uncertain: reconcile")?;
    }
    Ok(journal)
}

pub fn parse_tags(s: &str) -> Result<Vec<Id>> {
    s.split(',').map(str::parse).collect()
}
