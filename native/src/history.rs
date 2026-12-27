//! Inputs are open, read-only regular files. Never follow a path or change the
//! host descriptor's cursor. Changes in file identity and revision are verified
//! again by the host, after reading back the selected rows.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::os::fd::{FromRawFd, RawFd};
use std::os::unix::fs::FileExt;
type Span = (u64, usize);
const MAX_ROW: u64 = 16 * 1024 * 1024;
const MAX_KEYS: usize = 1_000_000;
fn unsupported() -> io::Error {
    ErrorKind::InvalidData.into()
}

#[derive(Deserialize, Copy, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Source {
    pub fd: RawFd,
    pub size: u64,
}

struct Snapshot {
    file: File,
    pos: u64,
    length: u64,
}
impl Read for Snapshot {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = (self.length - self.pos).min(buf.len() as u64) as usize;
        if n == 0 {
            return Ok(0);
        }
        let k = self.file.read_at(&mut buf[..n], self.pos)?;
        if k == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        self.pos += k as u64;
        Ok(k)
    }
}
impl Source {
    pub(crate) fn checked_file(self) -> io::Result<File> {
        Ok(self.open()?.file)
    }
    fn open(self) -> io::Result<Snapshot> {
        if self.fd < 0 || self.size > 8 * 1024 * 1024 * 1024 {
            return Err(unsupported());
        }
        // SAFETY: fcntl duplicates a descriptor without taking ownership of the original.
        // Invalid numbers fail through the OS. Close-on-exec is set atomically.
        let fd = unsafe { libc::fcntl(self.fd, libc::F_DUPFD_CLOEXEC, 3) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a successful F_DUPFD_CLOEXEC returns a distinct owned descriptor.
        let file = unsafe { File::from_raw_fd(fd) };
        let m = file.metadata()?;
        // SAFETY: F_GETFL reads the status flags of an open descriptor owned by file.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if !m.is_file()
            || m.len() != self.size
            || flags < 0
            || flags & libc::O_ACCMODE != libc::O_RDONLY
        {
            return Err(unsupported());
        }
        Ok(Snapshot {
            file,
            pos: 0,
            length: self.size,
        })
    }
    fn visit(self, mut visitor: impl FnMut(&str, Span) -> io::Result<()>) -> io::Result<()> {
        let mut f = BufReader::with_capacity(128 * 1024, self.open()?);
        let mut line = Vec::new();
        let mut offset = 0;
        while offset < self.size {
            line.clear();
            let len = f.by_ref().take(MAX_ROW + 1).read_until(b'\n', &mut line)?;
            if len == 0 || len as u64 > MAX_ROW {
                return Err(unsupported());
            }
            let span = (offset, len);
            offset += len as u64;
            let s = std::str::from_utf8(&line)
                .map_err(|_| unsupported())?
                .trim_ascii();
            if s.is_empty() {
                continue;
            }
            if !s.starts_with('{') || s.contains('\r') {
                return Err(unsupported());
            }
            visitor(s, span)?;
        }
        Ok(())
    }
}
#[derive(Deserialize)]
struct Observation {
    observation_id: Option<String>,
}
pub(crate) fn observation(input: Source, id: &str) -> io::Result<Vec<Span>> {
    let mut out = Vec::new();
    input.visit(|s, span| {
        let v: Observation = serde_json::from_str(s)?;
        if v.observation_id.as_deref().unwrap_or("") == id {
            if out.len() >= MAX_KEYS {
                return Err(unsupported());
            }
            out.push(span);
        }
        Ok(())
    })?;
    Ok(out)
}

#[derive(Deserialize)]
struct Link {
    result_id: Option<String>,
    event_id: Option<String>,
}
#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct View {
    ledger: Vec<Span>,
    results: Vec<Span>,
    events: Vec<Span>,
}
struct Position {
    first: u64,
    span: Span,
    event: String,
}

pub(crate) fn select(inputs: [Source; 3], sent: Vec<String>, limit: usize) -> io::Result<View> {
    if limit == 0 || limit > 10000 || sent.len() > MAX_KEYS {
        return Err(unsupported());
    }
    let [ledger, results, queue] = inputs;
    let mut recent = VecDeque::with_capacity(limit);
    ledger.visit(|s, span| {
        let link: Link = serde_json::from_str(s)?;
        if recent.len() == limit {
            recent.pop_front();
        }
        recent.push_back((span, link));
        Ok(())
    })?;
    let mut result_ids: HashSet<String> = sent.into_iter().collect();
    let mut event_ids = HashSet::new();
    let mut view = View {
        ledger: Vec::new(),
        results: Vec::new(),
        events: Vec::new(),
    };
    for (span, link) in recent {
        view.ledger.push(span);
        if let Some(id) = link.result_id {
            result_ids.insert(id);
        }
        if let Some(id) = link.event_id {
            event_ids.insert(id);
        }
    }
    // A Python dict keeps the first insertion position and the last value.
    // A newer, ineligible replacement must erase the previous association.
    let mut latest = HashMap::new();
    results.visit(|s, span| {
        let link: Link = serde_json::from_str(s)?;
        if let Some(id) = link.result_id.filter(|v| !v.is_empty()) {
            if latest.len() >= MAX_KEYS {
                return Err(unsupported());
            }
            let first = latest.get(&id).map_or(span.0, |v: &Position| v.first);
            latest.insert(
                id,
                Position {
                    first,
                    span,
                    event: link.event_id.unwrap_or_default(),
                },
            );
        }
        Ok(())
    })?;
    let mut relevant: Vec<_> = latest
        .into_iter()
        .filter_map(|(id, p)| {
            (result_ids.contains(&id) || event_ids.contains(&p.event)).then_some(p)
        })
        .collect();
    relevant.sort_unstable_by_key(|v| v.first);
    for v in relevant {
        view.results.push(v.span);
        event_ids.insert(v.event);
    }
    let mut events = HashMap::new();
    queue.visit(|s, span| {
        let row: Link = serde_json::from_str(s)?;
        if let Some(id) = row
            .event_id
            .filter(|k| !k.is_empty() && event_ids.contains(k))
        {
            events.insert(id, span);
        }
        Ok(())
    })?;
    view.events.extend(events.into_values());
    view.events.sort_unstable();
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, SeekFrom};
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SERIAL: AtomicUsize = AtomicUsize::new(0);
    fn fixture(lines: &[u8]) -> File {
        let path = std::env::temp_dir().join(format!(
            "hx-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut f, lines).unwrap();
        let item = File::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        item
    }
    fn src(f: &File) -> Source {
        Source {
            fd: f.as_raw_fd(),
            size: f.metadata().unwrap().len(),
        }
    }
    #[test]
    fn view_keeps_sent_late_and_latest_rows() {
        let a =
            fixture(b"{\"event_id\":\"old\"}\n\n{\"event_id\":\"near\"}\n{\"result_id\":\"late\"}");
        let b = fixture(
            br#"{"result_id":"old","event_id":"old"}
{"result_id":"late","event_id":"o"}
{"result_id":"next","event_id":"near"}
{"result_id":"sent","event_id":"d"}
{"result_id":"late","event_id":"new"}
"#,
        );
        let c=fixture(b"{\"event_id\":\"d\"}\n{\"event_id\":\"old\"}\n{\"event_id\":\"new\"}\n{\"event_id\":\"d\"}");
        let v = select([src(&a), src(&b), src(&c)], vec!["sent".into()], 2).unwrap();
        assert_eq!((v.ledger.len(), v.results.len(), v.events.len()), (2, 3, 2));
        assert!(v.results[0].0 > v.results[2].0 && v.results[1].0 < v.results[2].0);
        assert!(v.events[0].0 > 26);
    }
    #[test]
    fn replaced_association_is_not_eligible() {
        let a = fixture(b"{\"event_id\":\"near\"}");
        let b=fixture(b"{\"result_id\":\"r\",\"event_id\":\"near\"}\n{\"event_id\":\"old\",\"result_id\":\"r\"}");
        let v = select([src(&a), src(&b), src(&a)], vec![], 1).unwrap();
        assert!(v.results.is_empty());
    }
    #[test]
    fn invalid_and_partial_rows_require_fallback() {
        for s in [
            "[]",
            "null",
            "{\"event_id\":true}",
            "{\"event_id\":1}",
            "{\"event_id\":\"x\",\"event_id\":\"y\"}",
            "{\"a\":1}\r{\"a\":2}",
            "{\"x\"",
        ] {
            let a = fixture(s.as_bytes());
            assert!(select([src(&a); 3], vec![], 1).is_err(), "{s}");
        }
        let a = fixture(b"{\"ignore\":\"\xff\"}");
        assert!(select([src(&a); 3], vec![], 1).is_err());
    }
    #[test]
    fn retain_exact_observation_windows() {
        let mut a=fixture(b"{\"observation_id\":\"abc\"}\r\n{}\n{\"observation_id\":\"abc\"}\n{\"observation_id\":\"abcd\"}");
        a.seek(SeekFrom::Start(2)).unwrap();
        let v = observation(src(&a), "abc").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(a.stream_position().unwrap(), 2);
        assert_eq!(observation(src(&a), "").unwrap().len(), 1);
    }
    #[test]
    fn backpressure_and_revision_guards() {
        let a = fixture(b"{}\n");
        assert!(select([src(&a); 3], vec![], 0).is_err());
        assert!(select([src(&a); 3], vec![], 10001).is_err());
        let mut input = src(&a);
        input.size += 1;
        assert!(input.open().is_err());
        input.fd = -1;
        assert!(input.open().is_err());
        let rows = fixture(&vec![b' '; MAX_ROW as usize + 1]);
        assert!(observation(src(&rows), "").is_err());
    }
    #[test]
    fn no_write_handles() {
        let path = std::env::temp_dir().join(format!("hx-write-{}", std::process::id()));
        let a = File::create_new(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(src(&a).open().is_err());
    }
    #[test]
    fn bounded_abi_returns_required_without_overwrite() {
        let a = fixture(b"{\"observation_id\":\"current\"}");
        let msg = format!(
            r#"{{"op":"observation","input":{{"fd":{},"size":{}}},"observation_id":"current"}}"#,
            src(&a).fd,
            src(&a).size
        );
        let mut buf = [24u8; 64];
        let in_ptr = msg.as_ptr();
        let len = msg.len();
        // SAFETY: all non-null buffers in this test use their actual sizes or a subrange.
        unsafe {
            assert_eq!(
                crate::shushu_harness_call(std::ptr::null(), len, buf.as_mut_ptr(), 64),
                -1
            );
            let n = crate::shushu_harness_call(in_ptr, len, buf.as_mut_ptr(), 1);
            assert!(n > 1 && n <= 64);
            assert_eq!(buf, [24; 64]);
            assert_eq!(
                crate::shushu_harness_call(in_ptr, len, buf.as_mut_ptr(), 64),
                n
            );
            let got: Vec<Span> = serde_json::from_slice(&buf[..n as usize]).unwrap();
            assert_eq!(got, vec![(0, src(&a).size as usize)]);
        }
        assert!(crate::execute(b"{\"op\":\"send\"}").is_err());
    }
}
