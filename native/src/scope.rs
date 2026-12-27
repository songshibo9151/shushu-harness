//! Reverse-only lookup over the host's read-only descriptor.
//! Returned data contains byte positions only. Identity, source, time,
//! visibility and corrections are checked by the existing projection layer.
use crate::history::Source;
use serde::Deserialize;
use std::io::{self, ErrorKind};
use std::os::unix::fs::FileExt;

const MAX_LINE: usize = 16 * 1024 * 1024;
const INITIAL: usize = 128 * 1024;
const PAGE: usize = 2048;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scope {
    pub input: Source,
    pub room: String,
    pub person: String,
    // A zero line limit means the entire permitted history. Bounded recent
    // lookups use exactly the host reader's 8 MiB cap and physical line count.
    pub lines: usize,
    pub before: u64,
    pub take: usize,
}

#[derive(Deserialize)]
struct Identity {
    chat: Option<String>,
    person_id: Option<String>,
}

fn invalid() -> io::Error {
    ErrorKind::InvalidData.into()
}

use std::collections::hash_map::RandomState;
use std::fs::File;
use std::hash::BuildHasher;
use std::os::unix::fs::MetadataExt;
use std::sync::Mutex;

const MAX_INDEX: usize = 1_000_000;

#[derive(PartialEq, Eq)]
struct Revision(u64, u64, u64, i64, i64, i64, i64);

impl Revision {
    fn read(file: &File) -> io::Result<Self> {
        let s = file.metadata()?;
        Ok(Self(
            s.dev(),
            s.ino(),
            s.len(),
            s.mtime(),
            s.mtime_nsec(),
            s.ctime(),
            s.ctime_nsec(),
        ))
    }
}

// This is a candidate filter. An opaque tag cannot confer access. Even on a
// collision, the host reads the original row and requires exact scope equality.
struct Row {
    offset: u64,
    len: u32,
    room: u64,
    person: u64,
}
struct Index {
    rev: Revision,
    tags: RandomState,
    rows: Vec<Row>,
    end: u64,
    step: usize,
}
static CACHE: Mutex<Option<Index>> = Mutex::new(None);

impl Index {
    fn new(rev: Revision) -> Self {
        Self {
            end: rev.2,
            rev,
            tags: RandomState::new(),
            rows: Vec::new(),
            step: INITIAL,
        }
    }

    fn parse(&self, raw: &[u8], offset: u64, len: usize) -> io::Result<Row> {
        let text = std::str::from_utf8(raw).map_err(|_| invalid())?;
        // Unicode splitlines() and the byte reader differ on these inputs.
        if text.contains([
            '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}',
        ]) {
            return Err(invalid());
        }
        if text.trim_ascii().is_empty() {
            // Blank lines count toward the physical tail, but never match.
            return Ok(Row {
                offset,
                len: 0,
                room: 0,
                person: 0,
            });
        }
        let item: Identity = serde_json::from_str(text)?;
        Ok(Row {
            offset,
            len: len.try_into().map_err(|_| invalid())?,
            room: self.tags.hash_one(item.chat.as_deref().unwrap_or_default()),
            person: self
                .tags
                .hash_one(item.person_id.as_deref().unwrap_or_default()),
        })
    }

    fn extend(&mut self, file: &File) -> io::Result<()> {
        let mut bytes = Vec::new();
        let mut capacity = self.step;
        let (start, lo) = loop {
            let start = self.end.saturating_sub(capacity as u64);
            bytes.resize((self.end - start) as usize, 0);
            file.read_exact_at(&mut bytes, start)?;
            if start == 0 {
                break (0, 0);
            }
            if let Some(i) = bytes.iter().position(|&b| b == b'\n')
                && i + 1 < bytes.len()
            {
                break (start, i + 1);
            }
            if capacity >= MAX_LINE {
                return Err(invalid());
            }
            capacity = (capacity * 2).min(MAX_LINE);
        };
        let mut until = bytes.len();
        // Never publish a partial block when parsing or reading fails.
        let mut block = Vec::new();
        while until > lo {
            if self.rows.len() + block.len() >= MAX_INDEX {
                return Err(invalid());
            }
            let last = until - usize::from(bytes[until - 1] == b'\n');
            let pos = bytes[lo..last]
                .iter()
                .rposition(|v| *v == b'\n')
                .map_or(lo, |i| lo + i + 1);
            block.push(self.parse(&bytes[pos..last], start + pos as u64, until - pos)?);
            until = pos;
        }
        self.rows.extend(block);
        self.end = start + lo as u64;
        self.step = (self.step * 2).min(1024 * 1024);
        Ok(())
    }

    fn find(&mut self, file: &File, q: &Scope) -> io::Result<Vec<(u64, usize)>> {
        let room = self.tags.hash_one(&q.room);
        let person = self.tags.hash_one(&q.person);
        let mut i = self.rows.partition_point(|r| r.offset >= q.before);
        let floor = if q.lines == 0 {
            0
        } else {
            q.before.saturating_sub(8 * 1024 * 1024)
        };
        let mut selected = Vec::new();
        let mut left = if q.lines == 0 { usize::MAX } else { q.lines };
        while left > 0 && selected.len() < q.take {
            if i == self.rows.len() {
                if self.end == 0 {
                    break;
                }
                self.extend(file)?;
            }
            let row = &self.rows[i];
            i += 1;
            if row.offset >= q.before {
                continue;
            }
            if row.offset < floor {
                return Err(invalid());
            }
            left -= 1;
            if row.len > 0
                && (q.room.is_empty() || room == row.room)
                && (q.person.is_empty() || person == row.person)
            {
                selected.push((row.offset, row.len as usize));
            }
        }
        Ok(selected)
    }
}

pub(crate) fn page(q: Scope) -> io::Result<Vec<(u64, usize)>> {
    if q.room.is_empty() && q.person.is_empty()
        || q.before > q.input.size
        || q.lines > 100_000
        || q.take == 0
        || q.take > if q.lines == 0 { PAGE } else { 100_000 }
        || (q.lines != 0 && q.before != q.input.size)
    {
        return Err(invalid());
    }
    if q.before == 0 {
        return Ok(vec![]);
    }
    let file = q.input.checked_file()?;
    if q.before < q.input.size {
        let mut c = [0];
        file.read_exact_at(&mut c, q.before - 1)?;
        if c != *b"\n" {
            return Err(invalid());
        }
    }
    // A busy reader or a lock inherited across fork must never stall a
    // message. The host uses its established reader on this request.
    let mut cache = CACHE.try_lock().map_err(|_| invalid())?;
    let rev = Revision::read(&file)?;
    if rev.2 != q.input.size {
        return Err(invalid());
    }
    if cache.as_ref().is_none_or(|v| v.rev != rev) {
        *cache = Some(Index::new(rev))
    }
    let index = cache.as_mut().ok_or_else(invalid)?;
    let found = index.find(&file, &q)?;
    if index.rev != Revision::read(&file)? {
        *cache = None;
        return Err(invalid());
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SERIAL: Mutex<()> = Mutex::new(());
    fn run(
        data: &[u8],
        room: &str,
        person: &str,
        lines: usize,
        take: usize,
        before: usize,
    ) -> io::Result<Vec<(u64, usize)>> {
        let _serial = SERIAL.lock().unwrap();
        perform(data, room, person, lines, take, before)
    }
    fn perform(
        data: &[u8],
        room: &str,
        person: &str,
        lines: usize,
        take: usize,
        before: usize,
    ) -> io::Result<Vec<(u64, usize)>> {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let p = std::env::temp_dir().join(format!(
            "scope-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = File::create_new(&p)?;
        f.write_all(data)?;
        drop(f);
        let f = File::open(&p)?;
        std::fs::remove_file(&p)?;
        page(Scope {
            input: Source {
                fd: f.as_raw_fd(),
                size: data.len() as u64,
            },
            room: room.into(),
            person: person.into(),
            lines,
            take,
            before: before as u64,
        })
    }
    #[test]
    fn busy_cache_defers_without_waiting() {
        let _serial = SERIAL.lock().unwrap();
        let _held = CACHE.lock().unwrap();
        let data = b"{\"chat\":\"x\"}\n";
        assert!(perform(data, "x", "", 0, 1, data.len()).is_err());
    }
    #[test]
    fn order_and_room_person_intersection() {
        let one = "{\"chat\":\"甲\",\"person_id\":\"p\"}\n";
        let two = "{\"chat\":\"乙\",\"person_id\":\"p\"}\n";
        let data = format!("{one}{two}{one}\n");
        let a = run(data.as_bytes(), "甲", "p", 0, 2, data.len()).unwrap();
        assert_eq!(
            a,
            vec![((one.len() + two.len()) as u64, one.len()), (0, one.len())]
        );
        assert_eq!(
            run(data.as_bytes(), "甲", "p", 2, 5, data.len()).unwrap(),
            &a[..1]
        );
        assert_eq!(
            run(data.as_bytes(), "甲", "p", 0, 1, a[0].0 as usize).unwrap(),
            &a[1..]
        );
        assert!(run(data.as_bytes(), "", "", 0, 1, data.len()).is_err());
        assert!(run(data.as_bytes(), "甲", "p", 0, 2, 10).is_err());
    }
    #[test]
    fn one_record_larger_than_first_page() {
        let data = format!(
            "{{\"chat\":\"a\",\"text\":\"{}\"}}\n{{\"chat\":\"b\"}}",
            "x".repeat(INITIAL * 3)
        );
        let v = run(data.as_bytes(), "a", "", 0, 10, data.len()).unwrap();
        assert_eq!(v[0].0, 0);
    }
    #[test]
    fn blank_and_newline_and_split_boundary() {
        let row = b"{\"chat\":\"x\"}\n";
        let data = row.repeat(31000);
        let v = run(&data, "x", "", 21001, 21001, data.len()).unwrap();
        assert_eq!(v.len(), 21001);
        for (k, (o, len)) in v.iter().enumerate() {
            assert_eq!((*o as usize, *len), ((30999 - k) * row.len(), row.len()));
        }
        let data = b"\n{\"chat\":\"x\"}\n\n";
        assert!(run(data, "x", "", 1, 8, data.len()).unwrap().is_empty());
    }
    #[test]
    fn malformed_or_ambiguous_never_approximated() {
        for row in [
            "{",
            "{\"chat\":\"a\",\"chat\":\"b\"}",
            "{\"chat\":\"a\",\"text\":\"\u{2028}\"}",
        ] {
            assert!(run(row.as_bytes(), "a", "", 3, 1, row.len()).is_err());
        }
    }
}
