//! Receipt and conflict evidence. No text cache or persisted index.
//! Filtering by the authorized set is repeated on every turn.
use crate::{
    contract::*,
    store::{RETRIEVAL, Stamp, Store, USAGE},
};
use serde_json::{Value as V, json};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    sync::{Arc, Mutex},
};
const EDGES: &str = "durable_state/memory_center/neural_edges.jsonl";
type Cache<T> = Mutex<Option<(PathBuf, Stamp, Arc<T>)>>;
static GRAPH: Cache<Graph> = Mutex::new(None);
static VOTES: Cache<V> = Mutex::new(None);
#[derive(Default)]
struct Graph {
    edges: HashMap<String, Slot>,
    projects: HashMap<String, Vec<String>>,
}
#[derive(Default)]
struct Slot {
    links: [Vec<String>; 6],
}
fn push(v: &mut Vec<String>, x: &str, limit: usize) {
    if v.len() < limit && !v.iter().any(|s| s == x) {
        v.push(x.to_string());
    }
}
impl Graph {
    fn ingest(&mut self, v: &V) -> Result<()> {
        let a = s(&v["source"]).trim();
        let b = s(&v["target"]).trim();
        let rel = s(&v["relation"]).trim();
        let which = match rel {
            "contradicts" => 0,
            "supersedes" => 1,
            "supports" => 2,
            "documents" => 3,
            "related_to" => 4,
            "in_project" => 5,
            _ => return Ok(()),
        };
        if a.is_empty() || b.is_empty() || a.len() > 2048 || b.len() > 2048 {
            return Err("bad edge");
        }
        let slot = self.edges.entry(a.into()).or_default();
        match which {
            5 => {
                push(&mut slot.links[5], b, 16);
                push(self.projects.entry(b.into()).or_default(), a, 64);
            }
            _ => {
                push(&mut slot.links[which], b, 16);
                push(
                    &mut self.edges.entry(b.into()).or_default().links[which],
                    a,
                    16,
                );
            }
        }
        Ok(())
    }
    fn enrich(&self, args: &V) -> Result<V> {
        let rows = args["ranked"].as_array().ok_or("expected ranked")?;
        if rows.len() > 100 {
            return Err("too many ranked");
        }
        let pool: HashSet<_> = args["authorized"]
            .as_array()
            .ok_or("authorized ids required")?
            .iter()
            .filter_map(V::as_str)
            .collect();
        let domains: HashSet<_> = args["domains"]
            .as_array()
            .ok_or("domains required")?
            .iter()
            .filter_map(V::as_str)
            .collect();
        let valid = |r: &str| {
            pool.contains(r)
                && r.split_once(':')
                    .is_some_and(|(d, id)| domains.contains(d) && !id.is_empty())
        };
        let mut signals = vec![];
        let mut alerts = vec![];
        let mut clusters = vec![];
        let mut count = 0;
        let mut visible = 0usize;
        let empty = Slot::default();
        for row in rows {
            let id = s(&row["memory_id"]);
            if !valid(id) || id.split_once(':').map(|(d, _)| d) != row["domain"].as_str() {
                return Err("unauthorized row");
            }
            let slot = self.edges.get(id).unwrap_or(&empty);
            let n = |i: usize| {
                slot.links[i]
                    .iter()
                    .filter(|x| x.as_str() != id && valid(x))
                    .count()
            };
            let (opposed, superseded, supported, docs) = (n(0), n(1), n(2), n(3));
            // Withhold doubtful evidence even when the counter-source is not
            // visible, without returning its count, id, text or domain.
            let hold = !slot.links[0].is_empty() || !slot.links[1].is_empty();
            let mut peers = Vec::new();
            for i in [4, 2, 3] {
                for x in &slot.links[i] {
                    if x != id && valid(x) {
                        push(&mut peers, x, 4)
                    }
                }
            }
            for project in slot.links[5].iter().take(3) {
                if let Some(members) = self.projects.get(project) {
                    for x in members.iter().take(16) {
                        if x != id && valid(x) {
                            push(&mut peers, x, 4)
                        }
                    }
                }
            }
            let edges = opposed + superseded + supported + docs + n(4);
            visible += edges;
            if edges > 0 || !peers.is_empty() {
                count += 1
            }
            let mut signal = json!({"contradiction_count":opposed,"supersedes_count":superseded,
                "support_count":supported,"document_count":docs,"agent_use_count":0,
                "agent_use_count_scope":"not_exposed",
                "related_authorized_ids":peers,"conflict_alert":opposed+superseded>0});
            if opposed + superseded > 0 {
                let notice = "存在冲突或替代证据，请先复核有效版本。";
                signal["conflict_notice"] = notice.into();
                if alerts.len() < 8 {
                    alerts.push(json!({"memory_id":id,"domain":row["domain"],
                    "contradiction_count":opposed,"supersedes_count":superseded,"notice":notice}))
                }
            }
            if (supported > 0 || !peers.is_empty()) && clusters.len() < 8 {
                clusters.push(json!({"memory_id":id,"support_count":supported,
                    "document_count":docs,"related_authorized_ids":peers}))
            }
            signals.push(json!({"id":id,"hold":hold,"signal":signal}));
        }
        Ok(
            json!({"meta":{"enabled":true,"graph_available":true,"indexed_edge_count":visible,
            "count_scope":"ranked_authorized_links","annotated_count":count,
            "support_clusters":clusters,"conflict_alerts":alerts},"signals":signals}),
        )
    }
}
impl Store {
    pub(crate) fn evidence_version(&self) -> Result<[Option<Stamp>; 2]> {
        Ok([self.version(EDGES)?, self.version(USAGE)?])
    }
    fn cached<T: Default>(
        &self,
        name: &str,
        cache: &Cache<T>,
        consume: impl Fn(&mut T, &V) -> Result<()>,
    ) -> Result<(Stamp, Arc<T>)> {
        let stamp = self.version(name)?.ok_or("missing evidence")?;
        let mut cached = cache.lock().map_err(|_| "cache state")?;
        if let Some((root, st, data)) = cached.as_ref()
            && root == &self.root
            && *st == stamp
        {
            return Ok((stamp, data.clone()));
        }
        let mut data = T::default();
        self.scan(name, |row| consume(&mut data, &row))?;
        if self.version(name)? != Some(stamp) {
            return Err("snapshot drift");
        }
        let out = Arc::new(data);
        *cached = Some((self.root.clone(), stamp, out.clone()));
        Ok((stamp, out))
    }
    pub(crate) fn annotate(&self, args: &V) -> Result<V> {
        if self.version(EDGES)?.is_none() {
            return Ok(V::Null);
        }
        let (version, graph) = self.cached(EDGES, &GRAPH, Graph::ingest)?;
        let result = graph.enrich(args)?;
        if self.version(EDGES)? != Some(version) {
            return Err("graph drift");
        }
        Ok(result)
    }
    pub(crate) fn votes(&self) -> Result<V> {
        let (version, counts) = self.cached(USAGE, &VOTES, |counts, row| {
            if row["kind"] == "feedback" {
                let id = s(&row["memory_id"]);
                let label = s(&row["verdict"]);
                if id.is_empty() || label.is_empty() {
                    return Err("invalid feedback");
                }
                let value = &mut counts[id][label];
                *value = (value.as_u64().unwrap_or(0) + 1).into();
            }
            Ok(())
        })?;
        if self.version(USAGE)? != Some(version) {
            return Err("feedback drift");
        }
        Ok(if counts.is_null() {
            json!({})
        } else {
            (*counts).clone()
        })
    }
    /// Read newest-first in bounded blocks. No whole-file materialization,
    /// including after the append-only receipt ledger passes 128 MiB.
    pub(crate) fn retrieval(&self, key: &str) -> Result<V> {
        if key.is_empty() || key.len() > 512 {
            return Err("invalid retrieval id");
        }
        let version = self.version(RETRIEVAL)?.ok_or("missing retrievals")?;
        let mut f = self.open(RETRIEVAL, false, false)?;
        let mut offset = f.metadata().map_err(|_| "stat")?.len();
        let mut buf = [0; 65536];
        let mut line = Vec::new();
        let mut end = true;
        let mut found = V::Null;
        'blocks: while offset > 0 {
            let len = offset.min(buf.len() as u64) as usize;
            offset -= len as u64;
            f.seek(SeekFrom::Start(offset))
                .and_then(|_| f.read_exact(&mut buf[..len]))
                .map_err(|_| "read retrievals")?;
            for (i, &byte) in buf[..len].iter().enumerate().rev() {
                if end && byte != b'\n' {
                    return Err("incomplete retrievals");
                }
                end = false;
                if byte != b'\n' {
                    if line.len() >= 2 * 1024 * 1024 {
                        return Err("oversize receipt");
                    }
                    line.push(byte);
                    if offset != 0 || i > 0 {
                        continue;
                    }
                }
                if !line.iter().all(u8::is_ascii_whitespace) {
                    line.reverse();
                    let row: V = serde_json::from_slice(&line).map_err(|_| "invalid retrieval")?;
                    if row["kind"] == "retrieval" && row["event_id"] == key {
                        found = json!({"event_id":key,"kind":"retrieval","agent_id":row["agent_id"],"memory_ids":row["memory_ids"]});
                        break 'blocks;
                    }
                }
                line.clear();
            }
        }
        if self.version(RETRIEVAL)? != Some(version) {
            return Err("receipt drift");
        }
        Ok(found)
    }
}
