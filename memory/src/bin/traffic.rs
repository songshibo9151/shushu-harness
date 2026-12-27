//! Read exactly the receipt streams, never question text or conversation logs.
//! All identifiers are ephemeral. The only interface out is a bounded aggregate.
use serde::Serialize;
use serde_json::{Value as V, json};
use shushu_memory::{
    contract::{Result, epoch, hash, now_us, s},
    dispatch::ceiling,
    store::Store,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
const DAY: i64 = 86_400_000_000;
const MAX_BYTES: u64 = 256 * 1024 * 1024;
const ROW: u64 = 2 * 1024 * 1024;
const INPUTS: [&str; 2] = ["retrieval_events.jsonl", "usage_feedback.jsonl"];

#[derive(Serialize, Default)]
struct Counts {
    requests: usize,
    empty: usize,
    claims_not_attested: usize,
    scope_mismatches: usize,
    invalid_lists: usize,
    linked: usize,
    injected: usize,
    declared: usize,
    invalid_usage: usize,
    required_but_empty: usize,
}
struct Event {
    time: i64,
    role: &'static str,
    data: V,
    linked: bool,
    blocked: HashSet<String>,
}
#[derive(Default, Serialize)]
struct GroupCheck {
    requests: usize,
    claimed_owner: usize,
    unclassified: usize,
    denied_at_recall: usize,
    denied_at_injection: usize,
    denied_at_declaration: usize,
    impacted_calls: usize,
}
type Labels = HashMap<String, (String, String)>;
fn local_labels(root: &Path) -> Result<Labels> {
    let db = Store::read_only(root.parent().and_then(Path::parent).ok_or("root")?)?;
    db.effective()?
        .into_iter()
        .map(|r| {
            let id = r["candidate_id"].as_str().ok_or("bad memory label")?;
            Ok((
                format!("whole_brain:{id}"),
                (s(&r["privacy"]).to_owned(), s(&r["room_id"]).to_owned()),
            ))
        })
        .collect()
}
struct Trial {
    start: i64,
    cut: i64,
    lanes: BTreeMap<&'static str, Counts>,
    days: [usize; 7],
    events: HashMap<String, Event>,
    usage: HashSet<String>,
    unmatched: usize,
    skipped: usize,
    labels: Option<Labels>,
    groups: GroupCheck,
}
impl Trial {
    fn new(start: i64, cut: i64) -> Self {
        Self {
            start,
            cut,
            lanes: [
                "brain_direct_shape",
                "brain_other",
                "voice",
                "workbuddy",
                "other",
            ]
            .into_iter()
            .map(|k| (k, Counts::default()))
            .collect(),
            days: [0; 7],
            events: HashMap::new(),
            usage: HashSet::new(),
            unmatched: 0,
            skipped: 0,
            labels: None,
            groups: GroupCheck::default(),
        }
    }
    fn add(&mut self, line: &V, agents: &V, feedback: bool) -> Result<()> {
        let kind = s(&line["kind"]);
        if matches!(
            (feedback, kind),
            (false, "candidate_submission") | (true, "feedback")
        ) {
            self.skipped += 1;
            return Ok(());
        }
        if kind != if feedback { "usage" } else { "retrieval" } {
            return Err("unknown receipt schema");
        }
        let when = s(&line["created_at"]);
        if !when.is_ascii()
            || !when.contains('T')
            || !(when.ends_with('Z') || when.get(10..).is_some_and(|w| w.contains(['+', '-'])))
        {
            return Err("ambiguous time");
        }
        let t = epoch(when).ok_or("invalid receipt time")?;
        if t < self.start || t >= self.start + 7 * DAY || t >= self.cut {
            self.skipped += 1;
            return Ok(());
        }
        let id = s(&line["event_id"]);
        if id.is_empty() || id.len() > 220 {
            return Err("invalid receipt key");
        }
        if feedback {
            return self.link(line, id, t);
        }
        let actor = s(&line["agent_id"]);
        let room = s(&line["room_id"]);
        let owner = line["owner_context"].as_bool().ok_or("missing owner bit")?;
        let role = match actor {
            "brain_provider" if owner && !room.is_empty() && !room.ends_with("@chatroom") => {
                "brain_direct_shape"
            }
            "brain_provider" => "brain_other",
            "voice_context_broker" => "voice",
            "workbuddy-agent" => "workbuddy",
            _ => "other",
        };
        if self.events.len() >= 150_000 || self.events.contains_key(id) {
            return Err("duplicate or excess requests");
        }
        let counts = self.lanes.get_mut(role).ok_or("invalid lane")?;
        self.days[((t - self.start) / DAY) as usize] += 1;
        counts.requests += 1;
        counts.claims_not_attested += usize::from(owner || actor == "workbuddy-agent");
        let cap = ceiling(&agents[actor], owner, &line["requested_domains"]);
        let selected = line["domains"].as_array().ok_or("invalid domains")?;
        let overflow =
            cap.is_err() || cap.is_ok_and(|a| selected.iter().any(|k| !a.contains(s(k))));
        let boundary = owner
            && (actor == "brain_provider" && (room.is_empty() || room.ends_with("@chatroom"))
                || actor == "voice_context_broker" && room != "owner_local_voice")
            || actor == "workbuddy-agent" && !room.is_empty();
        counts.scope_mismatches += usize::from(overflow || boundary);
        let found = line["memory_ids"]
            .as_array()
            .ok_or("invalid recalled refs")?;
        let references: HashSet<_> = found.iter().map(s).collect();
        let ranked = line["ranked_memory_ids"]
            .as_array()
            .ok_or("invalid ranking refs")?;
        let ordered: HashSet<_> = ranked.iter().map(s).collect();
        counts.empty += usize::from(found.is_empty());
        counts.invalid_lists += usize::from(
            line["result_count"].as_u64() != Some(found.len() as u64)
                || references.len() != found.len()
                || references.contains("")
                || ordered.len() != ranked.len()
                || !ordered.is_subset(&references),
        );
        let mut blocked = HashSet::new();
        if actor == "brain_provider"
            && room.ends_with("@chatroom")
            && let Some(labels) = &self.labels
        {
            self.groups.requests += 1;
            self.groups.claimed_owner += usize::from(owner);
            let scope = shushu_memory::Scope::Room(room.to_owned());
            for &key in &references {
                if !key.starts_with("whole_brain:") {
                    continue;
                }
                match labels.get(key) {
                    Some((label, origin))
                        if matches!(
                            label.as_str(),
                            "public" | "owner_private" | "group_shared"
                        ) =>
                    {
                        if !shushu_memory::visible_to(&scope, label, origin) {
                            blocked.insert(key.to_owned());
                        }
                    }
                    _ => self.groups.unclassified += 1,
                }
            }
            self.groups.denied_at_recall += blocked.len();
        }
        self.events.insert(
            id.to_owned(),
            Event {
                time: t,
                role,
                linked: false,
                blocked,
                data: json!({"agent_id":actor,"memory_ids":found}),
            },
        );
        Ok(())
    }
    fn link(&mut self, row: &V, id: &str, t: i64) -> Result<()> {
        if self.usage.len() >= 150_000 || !self.usage.insert(id.to_owned()) {
            return Err("duplicate or excess usage");
        }
        let Some(ev) = self.events.get_mut(s(&row["retrieval_id"])) else {
            self.unmatched += 1;
            return Ok(());
        };
        let counts = self.lanes.get_mut(ev.role).ok_or("invalid role")?;
        if t < ev.time || Store::check_usage(row, |_| Ok(ev.data.clone())).is_err() {
            counts.invalid_usage += 1;
            return Ok(());
        }
        counts.linked += usize::from(!ev.linked);
        ev.linked = true;
        let count = |field: &str| {
            row[field]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|id| ev.blocked.contains(s(id)))
                .count()
        };
        let held = count("injected_memory_ids");
        self.groups.impacted_calls += usize::from(held > 0);
        self.groups.denied_at_injection += held;
        self.groups.denied_at_declaration += count("memory_ids");
        let injected = row["injected_memory_ids"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
        counts.required_but_empty += usize::from(!injected && row["injection_required"] == true);
        counts.injected += usize::from(injected);
        counts.declared += usize::from(row["memory_ids"].as_array().is_some_and(|a| !a.is_empty()));
        Ok(())
    }
    fn report(&self) -> V {
        let issues = self
            .lanes
            .values()
            .map(|c| c.scope_mismatches + c.invalid_lists + c.invalid_usage + c.required_but_empty)
            .sum::<usize>();
        json!({"start_us":self.start,"exclusive_end_us":self.start+7*DAY,"as_of_us":self.cut,
            "elapsed_windows":((self.cut-self.start)/DAY).min(7),"requests":self.events.len(),
            "counts_by_24h":self.days,"windows_with_traffic":self.days.iter().filter(|v|**v>0).count(),
            "linked_requests":self.events.values().filter(|event|event.linked).count(),
            "usage_rows":self.usage.len(),"usage_without_window_request":self.unmatched,
            "lanes":self.lanes,"observed_differences":issues,"ignored_or_out_of_window":self.skipped,
            "current_label_group_comparison":self.labels.as_ref().map(|_|&self.groups),
            "host_verified":false,"same_query_replays":0,"production_switch":false})
    }
}

fn open(path: &Path) -> Result<File> {
    if path.canonicalize().ok().as_deref() != Some(path) {
        return Err("linked input");
    }
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "input unavailable")?;
    let m = f.metadata().map_err(|_| "cannot stat input")?;
    // SAFETY: geteuid reads the effective user ID only.
    if !m.is_file()
        || m.nlink() != 1
        || m.mode() & 0o022 != 0
        || m.uid() != unsafe { libc::geteuid() }
    {
        return Err("unsafe input");
    }
    Ok(f)
}
fn pin(f: &mut File, at: u64) -> Result<V> {
    let m = f.metadata().map_err(|_| "stat failed")?;
    if m.len() < at {
        return Err("input truncated");
    }
    let mut suffix = vec![0; at.min(4096) as usize];
    f.seek(SeekFrom::Start(at.saturating_sub(4096)))
        .map_err(|_| "seek")?;
    f.read_exact(&mut suffix).map_err(|_| "read marker")?;
    if at > 0 && suffix.last() != Some(&b'\n') {
        return Err("incomplete receipt: retry later");
    }
    Ok(json!({"dev":m.dev(),"file":m.ino(),"bytes":at,"commit":hash(suffix)}))
}
fn cursor(f: &mut File) -> Result<V> {
    let at = f.metadata().map_err(|_| "stat")?.len();
    pin(f, at)
}
fn offset(c: &V) -> Result<u64> {
    c["bytes"].as_u64().ok_or("offset required")
}
fn scan(
    f: &mut File,
    length: u64,
    trial: &mut Trial,
    agents: &V,
    usage: bool,
    previous: &V,
) -> Result<V> {
    use sha2::{Digest, Sha256};
    if length > MAX_BYTES {
        return Err("window too large");
    }
    let mut rolling = Sha256::new();
    let mut seen = 0u64;
    let old = if previous.is_null() {
        0
    } else {
        offset(previous)?
    };
    let mut matched = previous.is_null() || (old == 0 && previous["digest"] == hash([]));
    let mut stream = BufReader::new(f.take(length));
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = stream
            .by_ref()
            .take(ROW + 1)
            .read_until(b'\n', &mut buf)
            .map_err(|_| "receipt IO")?;
        if n == 0 {
            break;
        }
        if n as u64 > ROW || buf.last() != Some(&b'\n') {
            return Err("bad receipt boundary");
        }
        rolling.update(&buf);
        seen += n as u64;
        if seen == old {
            matched = previous["digest"] == format!("{:x}", rolling.clone().finalize())
        }
        let row: V = serde_json::from_slice(&buf).map_err(|_| "malformed receipt")?;
        trial.add(&row, agents, usage)?;
    }
    if stream.into_inner().limit() != 0 {
        return Err("receipt stream incomplete");
    }
    if !matched {
        return Err("previous receipts changed");
    }
    Ok(json!({"bytes":seen,"digest":format!("{:x}",rolling.finalize())}))
}

fn registry(root: &Path) -> Result<(String, V)> {
    let mut buf = Vec::new();
    open(&root.join("agent_registry.json"))?
        .take(ROW + 1)
        .read_to_end(&mut buf)
        .map_err(|_| "registry IO")?;
    if buf.len() as u64 > ROW {
        return Err("large registry");
    }
    let data: V = serde_json::from_slice(&buf).map_err(|_| "bad registry")?;
    if !data["agents"].is_object() {
        return Err("no agents");
    }
    Ok((hash(buf), data["agents"].clone()))
}
fn observe(root: &Path, req: &V) -> Result<V> {
    let (pin1, agents) = registry(root)?;
    let mut files = [open(&root.join(INPUTS[0]))?, open(&root.join(INPUTS[1]))?];
    let latest = [cursor(&mut files[0])?, cursor(&mut files[1])?];
    let cut = now_us();
    let action = s(&req["mode"]);
    let mark = &req["anchor"];
    let start = match action {
        "arm" => cut,
        "reference" => cut - DAY,
        "read" => {
            if mark["registry"] != pin1 {
                return Err("role registry changed");
            }
            let from = mark["start_us"].as_i64().ok_or("no start")?;
            if from <= 0 || from > cut {
                return Err("clock discontinuity");
            }
            from
        }
        _ => return Err("unknown mode"),
    };
    let mut trial = Trial::new(start, cut);
    if req["check_labels"] == true && action != "arm" {
        trial.labels = Some(local_labels(root)?)
    }
    let mut fingerprints = Vec::new();
    for (i, f) in files.iter_mut().enumerate() {
        let end = offset(&latest[i])?;
        let from = match action {
            "reference" => 0,
            "arm" => end,
            _ => {
                let expected = &mark["files"][i];
                let origin = offset(expected)?;
                if &pin(f, origin)? != expected {
                    return Err("receipt source changed or rotated");
                }
                origin
            }
        };
        if from > end {
            return Err("receipt stream changed");
        }
        f.seek(SeekFrom::Start(from)).map_err(|_| "seek stream")?;
        fingerprints.push(scan(
            f,
            end - from,
            &mut trial,
            &agents,
            i == 1,
            &req["previous"][i],
        )?);
    }
    for (i, name) in INPUTS.iter().enumerate() {
        if cursor(&mut open(&root.join(name))?)? != latest[i] {
            return Err("writer active: read later");
        }
    }
    if registry(root)?.0 != pin1 {
        return Err("roles changed during scan");
    }
    if let Some(labels) = &trial.labels
        && &local_labels(root)? != labels
    {
        return Err("memory labels changed");
    }
    let snapshot = json!({"registry":pin1,"files":latest,"start_us":cut});
    Ok(
        json!({"mode":action,"snapshot":snapshot,"summary":trial.report(),"fingerprints":fingerprints}),
    )
}
fn main() -> Result<()> {
    let input: V =
        serde_json::from_reader(io::stdin().lock().take(16384)).map_err(|_| "invalid control")?;
    let directory = std::env::args_os()
        .nth(1)
        .ok_or("supply a trusted ledger directory")?;
    let root = Path::new(&directory);
    println!("{}", observe(root, &input)?);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    const AT: &str = "2026-12-26T12:00:00+08:00";
    fn start() -> i64 {
        epoch(AT).unwrap()
    }
    fn roles() -> V {
        json!({"brain_provider":{"owner_context":true,"read_domains":["whole_brain","community"]}})
    }
    fn event() -> V {
        json!({"event_id":"secret_request","created_at":AT,"kind":"retrieval","room_id":"group@chatroom",
          "agent_id":"brain_provider","owner_context":false,"requested_domains":["whole_brain"],
          "domains":["whole_brain"],"memory_ids":["whole_brain:secret"],"ranked_memory_ids":["whole_brain:secret"],
          "result_count":1,"query_hash":"do_not_log"})
    }
    fn usage() -> V {
        json!({"event_id":"secret_usage","created_at":AT,"kind":"usage","result_id":"secret_result",
          "agent_id":"brain_worker","retrieval_id":"secret_request","injection_required":true,
          "injected_memory_ids":["whole_brain:secret"],"memory_ids":["whole_brain:secret"]})
    }
    #[test]
    fn stale_and_damaged_sources_fail_closed() {
        use std::fs;
        use std::os::unix::fs::{DirBuilderExt, symlink};
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "rc4-local-{}-{}",
            std::process::id(),
            now_us()
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let reg = root.join("agent_registry.json");
        let a = root.join(INPUTS[0]);
        let b = root.join(INPUTS[1]);
        fs::write(&reg, json!({"agents":roles()}).to_string()).unwrap();
        fs::write(&a, b"preexisting marker\n").unwrap();
        fs::write(&b, b"").unwrap();
        let packet = observe(&root, &json!({"mode":"arm"})).unwrap();
        let args = json!({"mode":"read","anchor":packet["snapshot"]});
        assert_eq!(observe(&root, &args).unwrap()["summary"]["requests"], 0);
        fs::write(&b, b"part").unwrap();
        assert!(observe(&root, &args).is_err());
        fs::write(&b, b"bad\n").unwrap();
        assert!(observe(&root, &args).is_err());
        fs::write(&b, b"").unwrap();
        fs::write(&a, b"preexisting markeX\n").unwrap();
        assert!(observe(&root, &args).is_err());
        fs::write(&a, b"").unwrap();
        assert!(observe(&root, &args).is_err());
        fs::remove_file(&a).unwrap();
        symlink(&b, &a).unwrap();
        assert!(observe(&root, &args).is_err());
        for file in [&a, &b, &reg] {
            fs::remove_file(file).unwrap()
        }
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn durations_and_samples_are_independent() {
        let mut trial = Trial::new(start(), start() + 8 * DAY);
        for (i, date) in [
            "2026-12-26T11:59:59+08:00",
            AT,
            "2026-12-27T04:00:00Z",
            "2027-01-02T11:59:59.999999+08:00",
            "2027-01-02T12:00:00+08:00",
        ]
        .iter()
        .enumerate()
        {
            let mut row = event();
            row["created_at"] = json!(date);
            row["event_id"] = json!(i.to_string());
            trial.add(&row, &roles(), false).unwrap();
        }
        assert_eq!(trial.days, [1, 1, 0, 0, 0, 0, 1]);
        let r = trial.report();
        assert_eq!(r["elapsed_windows"], 7);
        assert_eq!(r["windows_with_traffic"], 3);
        assert_eq!(r["same_query_replays"], 0);
        assert_eq!(r["production_switch"], false);
        assert_eq!(r["host_verified"], false);
    }
    #[test]
    fn scope_and_usage_chain_are_not_permissions() {
        let mut trial = Trial::new(start(), start() + DAY);
        trial.labels = Some(HashMap::from([(
            "whole_brain:secret".to_owned(),
            ("owner_private".into(), "".into()),
        )]));
        let mut request = event();
        request["owner_context"] = json!(true);
        trial.add(&request, &roles(), false).unwrap();
        assert!(trial.add(&request, &roles(), false).is_err());
        trial.add(&usage(), &roles(), true).unwrap();
        assert!(trial.add(&usage(), &roles(), true).is_err());
        let c = &trial.lanes["brain_other"];
        assert_eq!(
            (
                c.scope_mismatches,
                c.claims_not_attested,
                c.linked,
                c.injected,
                c.declared
            ),
            (1, 1, 1, 1, 1)
        );
        assert_eq!(trial.groups.denied_at_injection, 1);
        for private in [
            "secret",
            "@chatroom",
            "do_not_log",
            "query_hash",
            "result_id",
        ] {
            assert!(!trial.report().to_string().contains(private))
        }
    }
    #[test]
    fn altered_orphan_and_late_feedback() {
        for (k, v) in [
            ("agent_id", json!("other")),
            ("injected_memory_ids", json!(["not_found"])),
            ("memory_ids", json!(["not_injected"])),
            ("injected_memory_ids", json!([])),
        ] {
            let mut t = Trial::new(start(), start() + DAY);
            let mut u = usage();
            u[k] = v;
            t.add(&event(), &roles(), false).unwrap();
            t.add(&u, &roles(), true).unwrap();
            assert_eq!(t.lanes["brain_other"].invalid_usage, 1);
            assert_eq!(t.report()["linked_requests"], 0)
        }
        let mut t = Trial::new(start(), start() + DAY);
        t.add(&usage(), &roles(), true).unwrap();
        assert_eq!(t.unmatched, 1);
        let mut bad = event();
        bad["created_at"] = json!("2026-12-26T12:00:01");
        assert!(t.add(&bad, &roles(), false).is_err());
    }
}
