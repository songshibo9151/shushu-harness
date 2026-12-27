//! Unified domain plan. Only host-resolved roles may enter this private interface.
//! The caller keeps host-specific evidence checks and obtains fresh grants each turn.
use crate::{contract::*, intent::intent};
use regex::Regex;
use serde_json::{Value as V, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;
fn names(x: &V) -> Result<BTreeSet<&str>> {
    x.as_array()
        .ok_or("invalid grant list")?
        .iter()
        .map(|n| {
            n.as_str()
                .filter(|v| !v.trim().is_empty())
                .ok_or("invalid grant")
        })
        .collect()
}
fn registered(agent: &V) -> Result<()> {
    if !agent.is_object() || agent.as_object().unwrap().is_empty() {
        return Err("memory agent is not registered");
    }
    if agent.get("enabled").is_some_and(|a| a != true) || agent["memory_role"] == "none" {
        return Err("memory agent is disabled");
    }
    Ok(())
}
/// Maximum read scope for a registered role, before intent and host proof.
/// Observers may only compare this ceiling, never issue grants.
pub fn ceiling<'a>(agent: &'a V, owner: bool, req: &V) -> Result<BTreeSet<&'a str>> {
    registered(agent)?;
    if owner && agent["owner_context"] != true {
        return Err("agent is not allowed to request owner memory context");
    }
    let mut allowed = names(&agent["read_domains"])?;
    let requested = names(req)?;
    if !requested.is_empty() {
        allowed.retain(|d| requested.contains(d))
    }
    Ok(allowed)
}
pub fn route(v: &V) -> Result<V> {
    let agent = &v["agent"];
    if v["write"] == true {
        registered(agent)?;
        let domain = s(&v["domain"]);
        if !names(&agent["write_domains"])?.contains(domain) {
            return Err("agent is not allowed to write this memory domain");
        }
        if !matches!(domain, "whole_brain" | "conversation_person" | "community") {
            return Err("not a candidate domain");
        }
        return Ok(json!({"domain":domain,"status":"needs_review"}));
    }
    let owner = v["owner"].as_bool().ok_or("invalid owner request")?;
    let mut allowed = ceiling(agent, owner, &v["requested"])?;
    let requested = names(&v["requested"])?;
    let q = s(&v["query"]);
    let mode = intent(q);
    if mode == "skip" {
        allowed.retain(|d| *d == "soul_safety")
    } else if v["task"] == true {
        allowed.retain(|d| *d == "workbuddy_bridge")
    } else if v["strict"] == true {
        allowed.retain(|d| *d == "whole_brain")
    }
    Ok(json!({"allowed":allowed,"requested":requested,"owner":owner,"intent":mode}))
}
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*舒舒(?:\s|[，,。.!！?？:：~～])+").unwrap());
static SEGMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[a-z0-9_-]{2,}|[\u{4e00}-\u{9fff}]{2,}").unwrap());
fn terms(v: &V) -> HashSet<String> {
    let text = norm(v, 800).to_lowercase();
    let mut t = ADDRESS.replace(&text, "").into_owned();
    let mut terms = HashSet::new();
    if "大赛 比赛 竞赛 参赛 报名 赛道 创新中国 创客中国"
        .split_whitespace()
        .any(|w| t.contains(w))
    {
        terms.extend(
            "参赛 报名 赛事 赛道 创客中国"
                .split_whitespace()
                .map(String::from),
        );
    }
    for w in "你还记得 你知道 告诉我 帮我 做了什么 有什么 为什么 是什么 是不是 能不能 可不可以 是否 这件事情 那件事情 这件事 那件事 的事情 的事 我们 你们 他们 那次 这次 记得 知道 请问 麻烦 怎么 如何 一下 了吗 吗 呢 这个项目 那个项目 这套 就是 工程 项目".split_whitespace(){
        t=t.replace(w," ");
    }
    for m in SEGMENT.find_iter(&t) {
        let word = m.as_str();
        terms.insert(word.to_string());
        if !word.is_ascii() {
            let chars: Vec<_> = word.chars().collect();
            terms.extend(chars.windows(2).map(|v| v.iter().collect::<String>()));
        }
    }
    terms
}
fn memory_id(domain: &str, row: &V) -> Option<String> {
    [
        "memory_id",
        "brain_id",
        "candidate_id",
        "note_id",
        "source_id",
    ]
    .iter()
    .map(|k| s(&row[k]))
    .find(|id| !id.is_empty())
    .map(|id| format!("{domain}:{id}"))
}
fn bonus(row: &V, now: i64) -> i64 {
    let stamp = if s(&row["created_at"]).is_empty() {
        &row["updated_at"]
    } else {
        &row["created_at"]
    };
    let Some(at) = epoch(s(stamp)) else { return 0 };
    let age = now.saturating_sub(at);
    for (days, amount) in [(1, 24), (7, 16), (30, 10), (365, 4)] {
        if age <= days * 86_400_000_000i64 {
            return amount;
        }
    }
    0
}
fn field(value: &V, key: &str) -> i64 {
    value[key]
        .as_i64()
        .unwrap_or_default()
        .clamp(-100_000_000, 100_000_000)
}
pub fn rank(v: &V) -> Result<V> {
    let terms = terms(&v["query"]);
    let now = now_us();
    let mut ranked = HashMap::<String, (i64, i64, V)>::new();
    for (domain, payload) in v["domains"].as_object().ok_or("domains")? {
        let cfg = &v["registry"]["domains"][domain];
        let auth = match field(cfg, "authority_rank") {
            0 => 80,
            a => a.clamp(0, 100),
        };
        let fresh = match s(&cfg["freshness"]) {
            "live" => 35,
            "signed" => 30,
            "recent" => 20,
            "reviewed" => 16,
            "evolving" => 10,
            _ => 0,
        };
        let rows: Vec<_> = match payload {
            V::Array(a) => a.iter().collect(),
            V::Object(o) => o.values().filter_map(V::as_array).flatten().collect(),
            _ => vec![],
        };
        for r in rows {
            let Some(id) = memory_id(domain, r) else {
                continue;
            };
            let haystack = canonical(r).to_lowercase();
            let mut rel = terms
                .iter()
                .filter(|t| crate::contains(&haystack, t))
                .count() as i64;
            if matches!(domain.as_str(), "global_recall" | "conversation_person")
                && matches!(
                    s(&r["recall_basis"]),
                    "same_conversation_recent_trip"
                        | "same_conversation_relationship"
                        | "same_conversation_approved_relationship"
                )
            {
                rel = rel.max(12);
            }
            let votes = &v["feedback"][&id];
            let needs = field(votes, "incorrect") > 0 || field(votes, "outdated") > 0;
            // Semantic evidence can qualify an authorized row even when its
            // Chinese paraphrase shares no bigram. Do not grant another domain,
            // suppress a task receipt, or let a disputed record take this path.
            if !needs && trusted(r, domain) && r["retrieval_signal"]["matched_intent"] == true {
                rel = rel.max(1);
            }
            let strength = field(votes, "helpful") * 4
                - field(votes, "unhelpful") * 2
                - field(votes, "irrelevant") * 3
                - (field(votes, "incorrect") + field(votes, "outdated")) * 8;
            let score = 200 - auth * 2 + rel * 12 + fresh + bonus(r, now) + strength;
            if ranked
                .get(&id)
                .is_none_or(|(a, b, _)| (score, rel) > (*a, *b))
            {
                let candidate = json!({"memory_id":id,"domain":domain,"authority":s(&cfg["authority"]),"memory_class":s(&cfg["memory_class"]),
                  "privacy_scope":s(&cfg["privacy_scope"]),"score":score,"relevance":rel,"review_needed":needs,"record":r});
                ranked.insert(id, (score, rel, candidate));
            }
        }
    }
    let mut out: Vec<_> = ranked.into_values().map(|(_, _, v)| v).collect();
    out.sort_by(|a, b| {
        field(b, "score")
            .cmp(&field(a, "score"))
            .then(s(&a["memory_id"]).cmp(s(&b["memory_id"])))
    });
    // If the domain was already selected, keep its native ordering in
    // its own slots. Do not turn a vague question into a new private read.
    if intent(s(&v["query"])) != "skip" {
        let slots: Vec<_> = out
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                (row["review_needed"] == false
                    && row["relevance"] != 0
                    && trusted(&row["record"], s(&row["domain"])))
                .then_some(i)
            })
            .collect();
        let records: Vec<_> = slots.iter().map(|i| out[*i].take()).collect();
        let score = |r: &V| {
            r["record"]["retrieval_signal"]["score"]
                .as_f64()
                .unwrap_or(0.)
        };
        let query = s(&v["query"]).trim().to_lowercase();
        let exact = |r: &V| s(&r["record"]["title"]).trim().to_lowercase() == query;
        let coverage =
            crate::coverage::Coverage::query(&query.chars().take(800).collect::<String>());
        let mut ranked: Vec<_> = records
            .into_iter()
            .map(|row| (score(&row) + coverage.bonus(&row), row))
            .collect();
        ranked.sort_by(|(sa, a), (sb, b)| exact(b).cmp(&exact(a)).then_with(|| sb.total_cmp(sa)));
        for (i, (_, row)) in slots.into_iter().zip(ranked) {
            out[i] = row
        }
    }
    out.truncate(field(v, "limit").clamp(0, 100) as usize);
    Ok(V::Array(out))
}
fn trusted(row: &V, domain: &str) -> bool {
    domain == "whole_brain"
        && row["governance"]["status"] == "approved"
        && row["retrieval_signal"]["private_rank"] == true
        && row["retrieval_signal"]["mode"] == "rust_native"
        && row["source_refs"]
            .as_array()
            .is_some_and(|a| a.iter().any(|item| !s(&item["ref"]).trim().is_empty()))
        && ![
            "revoked",
            "deleted",
            "retracted",
            "provisional",
            "review_needed",
        ]
        .iter()
        .any(|k| row.get(*k).is_some_and(|f| !f.is_null() && f != false))
}

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[《「【]([^》」】\r\n]{1,100})[》」】]").unwrap());
static RECREATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"新做|全新|新画|重新画").unwrap());
static OLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"复用|已有|既有|旧的").unwrap());
/// One attributable result for a *previously authorized* channel, or clarification.
/// Returns an index, never private text or an extra id.
pub fn pick(v: &V) -> Result<V> {
    let q = s(&v["query"]);
    let rows = v["rows"].as_array().ok_or("ranked rows")?;
    if intent(q) != "reviewed" || rows.is_empty() || rows.len() > 100 {
        return Ok(V::Null);
    }
    let now = now_us();
    let query = q.to_lowercase();
    if rows
        .iter()
        .filter(|r| {
            r["domain"] == "whole_brain"
                && s(&r["record"]["title"]).trim().to_lowercase() == query.trim()
        })
        .take(2)
        .count()
        > 1
    {
        return Ok(V::Null);
    }
    let mut choices = vec![];
    let mut withheld = 0f64;
    for (i, r) in rows.iter().enumerate() {
        let rec = &r["record"];
        let meta = &rec["governance"];
        let signal = &rec["retrieval_signal"];
        let id = s(&rec["brain_id"]);
        let score = signal["score"].as_f64().unwrap_or(0.);
        if s(&r["domain"]) == "whole_brain"
            && signal["mode"] == "rust_native"
            && (r["review_needed"] != false
                || r["neural_signals"]["conflict_alert"] == true
                || !trusted(rec, "whole_brain"))
        {
            // A disputed top match is not an invitation to substitute another
            // project with a lower score. Ask instead of inventing continuity.
            withheld = withheld.max(score);
        }
        if s(&r["domain"]) != "whole_brain"
            || id.is_empty()
            || r["memory_id"] != format!("whole_brain:{id}")
            || r["review_needed"] != false
            || r["neural_signals"]["conflict_alert"] == true
            || !trusted(rec, "whole_brain")
            || !matches!(s(&rec["confidence"]), "medium" | "high")
            || !date_or(&meta["valid_from"], i64::MIN).is_some_and(|x| x <= now)
            || !date_or(&meta["review_after"], i64::MAX).is_some_and(|x| now < x)
            || !date_or(&meta["expires_at"], i64::MAX).is_some_and(|x| now < x)
            || !epoch(s(&rec["updated_at"])).is_some_and(|x| x <= now)
        {
            continue;
        }
        let text = format!("{} {}", s(&rec["title"]), s(&rec["summary"])).to_lowercase();
        if !crate::grounding::consistent(&query, &text)
            || NAME.captures_iter(&query).any(|m| !text.contains(&m[1]))
            || (RECREATE.is_match(&query) && OLD.is_match(&text))
            || crate::payload::unsafe_text(&text)
        {
            continue;
        }
        if signal["matched_intent"] == true && score >= 25.
            || (signal["lexical"].as_f64().unwrap_or(0.) >= 12. && score >= 32.)
        {
            choices.push((score, i))
        }
    }
    choices.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(match choices.as_slice() {
        [] => V::Null,
        [best, ..] if withheld >= best.0 - 2. => V::Null,
        [a, b, ..]
            if a.0 - b.0 < 2.
                && rows[a.1]["record"]["retrieval_signal"]["matched_intent"]
                    == rows[b.1]["record"]["retrieval_signal"]["matched_intent"] =>
        {
            V::Null
        }
        [a, ..] => json!(a.1),
    })
}
