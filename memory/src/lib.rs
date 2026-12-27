//! Authorized in-memory ranking; separate native ledger and host bridge below.
//! No user query is persisted by the index.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
mod bridge;
pub mod calendar;
pub mod contract;
mod coverage;
pub mod dispatch;
mod domains;
mod evidence;
mod facets;
mod grounding;
pub mod intent;
pub mod ledger;
mod payload;
pub mod session;
pub mod store;
use facets::Facets;

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
struct Config {
    #[serde(rename = "_STOP_TERMS")]
    stop: HashSet<String>,
    concept_clusters: Vec<Vec<String>>,
    kinds: HashMap<String, String>,
    hot_active_reasons: HashSet<String>,
    frozen_unverifiable_reasons: HashSet<String>,
}
static CFG: LazyLock<Config> =
    LazyLock::new(|| serde_json::from_str(include_str!("lexicon.json")).expect("compiled lexicon"));
pub fn tier(domain: &str, action: &str, reason: &str, new: bool) -> &'static str {
    if domain == "correction" || matches!(action, "approve" | "reject" | "correct") {
        "hot_active"
    } else if CFG.frozen_unverifiable_reasons.contains(reason) {
        "frozen_unverifiable"
    } else if new || CFG.hot_active_reasons.contains(reason) {
        "hot_active"
    } else {
        "warm_followup"
    }
}
#[derive(Deserialize)]
pub struct Row {
    candidate_id: String,
    status: String,
    privacy: String,
    room_id: String,
    title: String,
    summary: String,
    kind: String,
    confidence: String,
    tags: Vec<String>,
    #[serde(default)]
    source_type: String,
    // UTC microseconds; adapter must reject invalid or missing conversion.
    valid_from_us: i64,
    expires_us: i64,
    review_us: i64,
}
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Owner,
    Public,
    Room(String),
}
pub fn visible_to(scope: &Scope, privacy: &str, room: &str) -> bool {
    match privacy {
        "owner_private" => matches!(scope, Scope::Owner),
        "group_shared" => {
            matches!(scope, Scope::Owner)
                || matches!(scope,Scope::Room(id) if !id.is_empty() && id==room)
        }
        "public" => true,
        _ => false,
    }
}
#[derive(Deserialize)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub relation: String,
}
#[derive(Serialize, Debug)]
pub struct Hit {
    pub matched_intent: bool,
    pub id: String,
    pub score: f64,
    pub lexical: f64,
    pub bm25f: f64,
    pub concepts: usize,
    pub review_needed: bool,
    pub related: Vec<String>,
}
impl Row {
    pub fn deadlines(&self) -> [i64; 3] {
        [self.valid_from_us, self.expires_us, self.review_us]
    }
    fn visible(&self, scope: &Scope, now: i64) -> bool {
        self.status == "approved"
            && !self.candidate_id.is_empty()
            && self.valid_from_us <= now
            && now < self.expires_us.min(self.review_us)
            && visible_to(scope, &self.privacy, &self.room_id)
    }
    fn diagnostic(&self) -> bool {
        self.tags.iter().any(|s| s == "task_completion_report")
            && self.summary.to_ascii_lowercase().contains("<heartbeat")
    }
}
static HAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\u{3400}-\u{9fff}]+").unwrap());
static IDENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-z0-9][a-z0-9_-]+").unwrap());
static LATIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-z0-9][a-z0-9._-]+").unwrap());
static STRICT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("舒舒.{0,8}(身形|体型|头身)标准").unwrap());
fn contains(text: &str, t: &str) -> bool {
    if !t.is_ascii() || !t.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
        return text.contains(t);
    }
    let boundary = |i| {
        !text
            .as_bytes()
            .get(i)
            .is_some_and(u8::is_ascii_alphanumeric)
    };
    text.match_indices(t)
        .any(|(i, _)| boundary(i.wrapping_sub(1)) && boundary(i + t.len()))
}
fn grams(s: &str, max: usize, mut f: impl FnMut(String)) {
    for m in HAN.find_iter(s) {
        let chars: Vec<_> = m.as_str().chars().collect();
        for n in 2..=max {
            for w in chars.windows(n) {
                f(w.iter().collect())
            }
        }
    }
}
fn terms(q: &str) -> Vec<String> {
    let mut ts: HashSet<_> = IDENT.find_iter(q).map(|m| m.as_str().to_owned()).collect();
    grams(q, 4, |t| {
        if !matches!(
            t.as_str(),
            "我们"
                | "你们"
                | "他们"
                | "这个"
                | "那个"
                | "什么"
                | "怎么"
                | "应该"
                | "可以"
                | "舒舒"
        ) {
            ts.insert(t);
        }
    });
    let mut v: Vec<_> = ts.into_iter().collect();
    v.sort_by_cached_key(|s| (std::cmp::Reverse(s.chars().count()), s.clone()));
    v.truncate(80);
    v
}
fn tokens(s: &str, concepts: bool) -> Vec<String> {
    let mut v = Vec::new();
    for m in LATIN.find_iter(s).map(|m| m.as_str()) {
        if matches!(m, "true" | "false" | "none" | "null" | "http" | "https") {
            continue;
        }
        v.push(m.to_owned());
        if m.contains(['_', '-']) {
            v.extend(
                m.split(['_', '-'])
                    .filter(|t| t.len() > 1)
                    .map(String::from),
            )
        }
    }
    grams(s, 3, |t| {
        if !CFG.stop.contains(&t) {
            v.push(t)
        }
    });
    if concepts {
        for (i, aliases) in CFG.concept_clusters.iter().enumerate() {
            if aliases.iter().any(|a| contains(s, a)) {
                v.push(format!("__concept_{i}__"))
            }
        }
    }
    v
}
fn joint_title(pair: Option<(&str, &str)>, d: &Doc) -> bool {
    pair.is_some_and(|(a, b)| {
        [a, b]
            .iter()
            .all(|s| contains(&d.fields[0], s) || contains(&d.fields[2], s))
    })
}
struct Doc {
    facets: Facets,
    heading: Facets,
    row: Row,
    fields: [String; 4],
    length: f64,
}
#[derive(Default)]
struct Posting {
    docs: Vec<(usize, f64)>,
    idf: f64,
}
pub struct Index {
    docs: Vec<Doc>,
    inverted: HashMap<String, Posting>,
    links: HashMap<String, Vec<String>>,
    disputed: HashSet<String>,
    owner: bool,
}
impl Index {
    pub fn build(
        rows: Vec<Row>,
        scope: Scope,
        now: i64,
        edges: Vec<Edge>,
    ) -> Result<Self, &'static str> {
        let mut ids = HashSet::new();
        let mut docs = vec![];
        let mut inverted = HashMap::<String, Posting>::new();
        for row in rows
            .into_iter()
            .filter(|r| r.visible(&scope, now) && !r.diagnostic())
        {
            if !ids.insert(row.candidate_id.clone()) {
                return Err("ambiguous revision");
            }
            let fields = [
                row.title.to_lowercase(),
                row.tags.join(" ").to_lowercase(),
                row.summary.to_lowercase(),
                CFG.kinds.get(&row.kind).unwrap_or(&row.kind).to_lowercase(),
            ];
            let mut freq = HashMap::<String, u64>::new();
            for (i, field) in fields.iter().enumerate() {
                for term in tokens(field, i != 3) {
                    *freq.entry(term).or_default() += [32, 26, 10, 14][i]
                }
            }
            let length = (freq.values().sum::<u64>() as f64 / 10.).max(1.);
            for (term, f) in freq {
                inverted
                    .entry(term)
                    .or_default()
                    .docs
                    .push((docs.len(), f as f64 / 10.))
            }
            docs.push(Doc {
                facets: Facets::new(&format!("{} {} {}", fields[0], fields[1], fields[2])),
                heading: Facets::new(&fields[0]),
                row,
                fields,
                length,
            });
        }
        let n = docs.len() as f64;
        let avg = docs.iter().map(|d| d.length).sum::<f64>() / n.max(1.);
        for p in inverted.values_mut() {
            let df = p.docs.len() as f64;
            p.idf = (1. + (n - df + 0.5) / (df + 0.5)).ln();
            for (i, tf) in &mut p.docs {
                *tf = *tf * 2.5 / (*tf + 1.5 * (0.35 + 0.65 * docs[*i].length / avg))
            }
        }
        let mut links = HashMap::<String, Vec<String>>::new();
        let mut disputed = HashSet::new();
        for e in edges {
            if e.from == e.to || !ids.contains(&e.from) || !ids.contains(&e.to) {
                continue;
            }
            for (a, b) in [(&e.from, &e.to), (&e.to, &e.from)] {
                match e.relation.as_str() {
                    "contradicts" | "supersedes" => {
                        disputed.insert(a.clone());
                    }
                    "related_to" | "supports" | "documents" => {
                        let list = links.entry(a.clone()).or_default();
                        if list.len() < 4 && !list.contains(b) {
                            list.push(b.clone())
                        }
                    }
                    _ => (),
                }
            }
        }
        Ok(Self {
            docs,
            inverted,
            links,
            disputed,
            owner: matches!(scope, Scope::Owner),
        })
    }
    pub fn query(&self, q: &str, limit: usize) -> Vec<Hit> {
        let q = q.chars().take(800).collect::<String>().to_lowercase();
        let terms = terms(&q);
        if terms.is_empty() || limit == 0 {
            return vec![];
        }
        let any = |words: &[&str]| words.iter().any(|s| q.contains(s));
        let strict = any(&["舒舒", "facedna"])
            && any(&["头身", "身形", "体型"])
            && any(&["定下", "确认", "统一", "正式", "标准", "用几", "多少"])
            && !any(&[
                "对比", "候选", "试过", "曾经", "旧版", "分别", "相比", "和谁", "以及", "另外",
            ]);
        let n = self.docs.len();
        let mut lex = vec![0f64; n];
        let mut bm = vec![0f64; n];
        let mut hits = vec![0usize; n];
        let mut seen = HashMap::new();
        for t in tokens(&q, true) {
            let count = seen.entry(t.clone()).or_insert(0);
            *count += 1;
            if *count > 3 {
                continue;
            }
            if let Some(p) = self.inverted.get(&t) {
                let concept = t.starts_with("__concept_");
                for &(i, tf) in &p.docs {
                    bm[i] += tf * if concept { 1.8 } else { p.idf };
                    if concept && *count == 1 {
                        hits[i] += 1
                    }
                }
            }
        }
        if seen.is_empty() && !strict {
            return vec![];
        }
        for (i, d) in self.docs.iter().enumerate() {
            if strict && !STRICT.is_match(&d.row.title) {
                continue;
            }
            for t in &terms {
                for (j, w) in [4., 3., 1.].into_iter().enumerate() {
                    let field = &d.fields[j];
                    if if self.owner && !strict {
                        contains(field, t)
                    } else {
                        field.contains(t)
                    } {
                        lex[i] += w
                    }
                }
                if t == &d.fields[3] {
                    lex[i] += 1.5
                }
            }
        }
        let positions = |scores: &[f64], min: f64| {
            let mut order: Vec<_> = (0..n).filter(|&i| scores[i] >= min).collect();
            order.sort_by(|&i, &j| {
                scores[j]
                    .total_cmp(&scores[i])
                    .then(self.docs[i].row.title.cmp(&self.docs[j].row.title))
            });
            let max = order.first().map_or(1., |&i| scores[i]);
            let mut pos = vec![0usize; n];
            for (rank, i) in order.into_iter().enumerate() {
                pos[i] = rank + 1
            }
            (pos, max)
        };
        let (lp, lm) = positions(&lex, 2.);
        let (bp, bm_max) = positions(&bm, 2.8);
        let facets = self.owner.then(|| Facets::question(&q));
        let pair = Facets::joint(&q).filter(|_| self.owner);
        let mut scores = vec![];
        for (i, d) in self.docs.iter().enumerate() {
            if strict {
                if STRICT.is_match(&d.row.title) {
                    scores.push((i, lex[i]))
                }
                continue;
            }
            let affinity = facets.map_or(0., |f| f.score(d.facets, d.heading));
            let joint = joint_title(pair, d);
            if (lp[i] == 0 && (hits[i] == 0 || bp[i] == 0) && affinity <= 0. && !joint)
                || affinity < 0.
            {
                continue;
            }
            let rrf = |rank: usize, weight: f64| {
                if rank == 0 {
                    0.
                } else {
                    weight / (20. + rank as f64)
                }
            };
            let mut score = 100. * (rrf(lp[i], 2.2) + rrf(bp[i], 1.1))
                + 9.5 * lex[i] / lm
                + 4.5 * bm[i] / bm_max;
            if hits[i] > 0 {
                score += 2.4
            }
            if d.row.confidence == "high"
                && matches!(
                    d.row.kind.as_str(),
                    "principle" | "method" | "identity" | "decision" | "milestone"
                )
            {
                score += if hits[i] > 0 { 1.6 } else { 0.55 }
            }
            if self.owner
                && !any(&[
                    "回执",
                    "进度",
                    "任务结果",
                    "运行状态",
                    "刚才",
                    "今天",
                    "最新",
                    "执行情况",
                    "任务报告",
                    "播报",
                    "完成了吗",
                    "日志",
                ])
            {
                if matches!(
                    d.row.source_type.as_str(),
                    "owner_statement" | "codex_owner_statement" | "owner_instruction"
                ) {
                    score += if affinity > 0. { 13. } else { 6. };
                } else if matches!(
                    d.row.source_type.as_str(),
                    "task_completion" | "voice_session_summary"
                ) {
                    score *= 0.55;
                }
            }
            score += affinity + if joint { 32. } else { 0. };
            scores.push((i, (score * 10000.).round() / 10000.));
        }
        // Title equality is a locator, not additional factual confidence.
        // Do not admit new rows, lift holds, or promote across authority lanes.
        let exact = |i: usize| self.owner && !strict && self.docs[i].fields[0].trim() == q.trim();
        scores.sort_by(|&(i, a), &(j, b)| {
            exact(j)
                .cmp(&exact(i))
                .then_with(|| b.total_cmp(&a))
                .then(self.docs[i].row.title.cmp(&self.docs[j].row.title))
                .then(
                    self.docs[i]
                        .row
                        .candidate_id
                        .cmp(&self.docs[j].row.candidate_id),
                )
        });
        scores
            .into_iter()
            .take(limit)
            .map(|(i, score)| {
                let id = &self.docs[i].row.candidate_id;
                let related = self.links.get(id).cloned().unwrap_or_default();
                let review_needed = self.disputed.contains(id);
                Hit {
                    matched_intent: self.owner
                        && !strict
                        && (facets.is_some_and(|f| {
                            f.score(self.docs[i].facets, self.docs[i].heading) > 0.
                        }) || joint_title(pair, &self.docs[i])),
                    id: id.clone(),
                    score,
                    lexical: lex[i],
                    bm25f: bm[i],
                    concepts: hits[i],
                    review_needed,
                    related,
                }
            })
            .collect()
    }
}
