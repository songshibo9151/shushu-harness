//! Supplemental domains: the enclosing authority holds its existing domain
//! lock through identity/evidence checks and the native ledger calls.
//! No runtime DB, raw chats, roster or free-form paths are accepted.
use crate::{contract::*, payload::unsafe_text, store::Store};
use serde_json::Value as V;
use std::collections::HashMap;
#[derive(Debug, PartialEq, Clone, Copy)]
enum Kind {
    Person,
    Community,
    Correction,
}
use Kind::*;
impl Kind {
    fn from(name: &str) -> Result<Self> {
        match name {
            "conversation_person" => Ok(Person),
            "community" => Ok(Community),
            "correction" => Ok(Correction),
            _ => Err("unsupported domain"),
        }
    }
    fn files(self) -> (&'static str, &'static str) {
        match self {
            Person => (
                "durable_state/brain/memory_candidates.jsonl",
                "durable_state/brain/memory_candidate_transitions.jsonl",
            ),
            Community => (
                "durable_state/community_memory/candidates.jsonl",
                "durable_state/community_memory/candidate_transitions.jsonl",
            ),
            Correction => (
                "durable_state/memory_center/correction_candidates.jsonl",
                "durable_state/memory_center/correction_reviews.jsonl",
            ),
        }
    }
    fn value(self) -> (&'static str, &'static str) {
        match self {
            Person => ("fact", "effective_fact"),
            Community => ("statement", "effective_statement"),
            Correction => ("corrected_fact", "corrected_fact"),
        }
    }
}
fn replay(kind: Kind, mut rows: Vec<V>, changes: &[V]) -> Result<Vec<V>> {
    let (src, dst) = kind.value();
    let mut pos = HashMap::new();
    for (i, row) in rows.iter_mut().enumerate() {
        let id = s(&row["candidate_id"]);
        if id.is_empty() || pos.insert(id.to_owned(), i).is_some() {
            return Err("invalid domain candidate");
        }
        if s(&row["status"]).is_empty() {
            row["status"] = "needs_review".into()
        }
        if row["status"] != "needs_review" {
            return Err("unreviewed domain base");
        }
        if kind == Correction {
            continue;
        }
        row[dst] = s(&row[src]).into();
        row["last_action"] = "created".into();
        row["updated_at"] = s(&row["created_at"]).into();
        row["last_reason"] = "".into();
        row["last_actor"] = "".into();
        if kind == Person {
            row["transition_id"] = "".into();
            row["effective_kind"] = if s(&row["kind"]).is_empty() {
                "conversation_fact".into()
            } else {
                row["kind"].clone()
            };
        }
    }
    for t in changes {
        let idx = *pos
            .get(s(&t["candidate_id"]))
            .ok_or("orphan domain transition")?;
        let r = &mut rows[idx];
        validate_transition(kind, r, t)?;
        r["status"] = t["to_status"].clone();
        for (key, from) in [
            ("last_action", "action"),
            ("last_actor", "actor"),
            ("last_reason", "reason"),
        ] {
            r[key] = s(&t[from]).into();
        }
        if kind == Correction {
            r["reviewed_at"] = s(&t["created_at"]).into();
            r["review_id"] = s(&t["review_id"]).into();
            r["corrected_fact"] = s(&t["corrected_fact"]).into();
            continue;
        }
        if !s(&t[src]).is_empty() {
            r[dst] = t[src].clone()
        }
        r["updated_at"] = s(&t["created_at"]).into();
        if kind == Person {
            r["transition_id"] = s(&t["transition_id"]).into();
            for (key, from) in [
                ("effective_kind", "canonical_kind"),
                ("memory_tier", "memory_tier"),
                ("expires_at", "expires_at"),
            ] {
                if !s(&t[from]).is_empty() {
                    r[key] = t[from].clone()
                }
            }
        }
    }
    Ok(rows)
}
fn validate_transition(kind: Kind, r: &V, t: &V) -> Result<()> {
    if r["status"] != t["from_status"]
        || r["candidate_id"] != t["candidate_id"]
        || s(&t["created_at"]).is_empty()
    {
        return Err("stale domain transition");
    }
    let dest = match (kind, s(&r["status"]), s(&t["action"])) {
        (Correction, "needs_review", "correct") => "corrected",
        (Correction, "needs_review", "dismiss") => "dismissed",
        (Correction, "needs_review", "revoke") => "revoked",
        (Person | Community, "needs_review", "approve" | "correct")
        | (Person | Community, "approved", "correct") => "approved",
        (Person | Community, "needs_review", "reject") => "rejected",
        (Person | Community, "approved", "revoke") => "revoked",
        _ => return Err("unsupported domain transition"),
    };
    if t["to_status"] != dest {
        return Err("incorrect domain target");
    }
    Ok(())
}
impl Store {
    pub(crate) fn domain_locked(&self, domain: &str) -> Result<Vec<V>> {
        let kind = Kind::from(domain)?;
        let (data, history) = kind.files();
        let before = (self.version(data)?, self.version(history)?);
        let rows = replay(kind, self.load(data)?, &self.load(history)?)?;
        if before != (self.version(data)?, self.version(history)?) {
            return Err("domain snapshot drift");
        }
        Ok(rows)
    }
    pub(crate) fn domain_append_locked(&self, v: &V) -> Result<()> {
        let name = s(&v["domain"]);
        let kind = Kind::from(name)?;
        let record = &v["record"];
        let (data, history) = kind.files();
        let expected = [
            (data, self.version(data)?),
            (history, self.version(history)?),
        ];
        let rows = self.domain_locked(name)?;
        let id = s(&record["candidate_id"]);
        if id.is_empty() || epoch(s(&record["created_at"])).is_none() {
            return Err("bad domain fields");
        }
        let found = rows.iter().find(|r| r["candidate_id"] == id);
        let (src, _) = kind.value();
        if v["transition"] == true {
            let old = found.ok_or("no current domain candidate")?;
            if v["previous"] != *old {
                return Err("domain revision conflict");
            }
            validate_transition(kind, old, record)?;
            if s(&record["actor"]).is_empty() || s(&record["reason"]).is_empty() {
                return Err("missing review identity");
            }
            if record["to_status"] == "approved"
                && (v["identity_verified"] != true
                    || s(&record[src]).is_empty()
                    || unsafe_text(s(&record[src])))
            {
                return Err("approval blocked");
            }
            if kind == Correction
                && (old["memory_id"] != record["memory_id"]
                    || (record["action"] != "dismiss"
                        && !s(&record["memory_id"]).starts_with("conversation_person:memory_")))
            {
                return Err("wrong correction authority");
            }
            self.append_if(history, record, &expected)
        } else {
            if record["status"] != "needs_review" || found.is_some() {
                return Err("not a new candidate");
            }
            if kind != Correction
                && (s(&record[src]).is_empty()
                    || unsafe_text(s(&record[src]))
                    || s(&record["fingerprint"]).is_empty())
            {
                return Err("invalid candidate");
            }
            if kind == Community && !s(&record["chat"]).ends_with("@chatroom") {
                return Err("invalid community");
            }
            self.append_if(data, record, &expected)
        }
    }
}
