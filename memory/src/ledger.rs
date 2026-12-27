//! Whole-brain: replay, projection and ledger transition protocol.
use crate::{Index, Row, Scope, contract::*, payload::payload, store::*};
use serde_json::{Value as V, json};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::PathBuf,
    sync::{Arc, Mutex},
};
fn merge(row: &mut V, patch: &V) -> Result<()> {
    if !patch.is_null() {
        let m = patch.as_object().ok_or("bad patch")?;
        row.as_object_mut()
            .ok_or("not an object")?
            .extend(m.clone());
    }
    Ok(())
}
fn apply(row: &mut V, t: &V) -> Result<()> {
    let status = s(&row["status"]);
    if t["from_status"] != status || target(s(&t["action"]), status)? != s(&t["to_status"]) {
        return Err("broken transition chain");
    }
    if s(&t["created_at"]).is_empty()
        || t["patch"].as_object().is_some_and(|m| {
            m.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "kind"
                        | "title"
                        | "summary"
                        | "tags"
                        | "privacy"
                        | "room_id"
                        | "related_ids"
                        | "source_refs"
                        | "fingerprint"
                        | "confidence"
                        | "review_after"
                        | "expires_at"
                        | "valid_from"
                )
            })
        })
    {
        return Err("illegal transition");
    }
    merge(row, &t["patch"])?;
    for (dest, from) in [
        ("status", "to_status"),
        ("updated_at", "created_at"),
        ("last_action", "action"),
        ("last_actor", "actor"),
        ("last_reason", "reason"),
    ] {
        row[dest] = s(&t[from]).into();
    }
    if !t["result_revision"].is_null() && t["result_revision"] != revision(row) {
        return Err("bad transition revision");
    }
    Ok(())
}
fn target(action: &str, from: &str) -> Result<&'static str> {
    match (action, from) {
        ("approve" | "correct", "needs_review")
        | ("correct", "approved")
        | ("restore", "revoked") => Ok("approved"),
        ("revoke", "approved") => Ok("revoked"),
        ("reject", "needs_review") => Ok("rejected"),
        _ => Err("unsupported transition"),
    }
}
pub fn replay(mut rows: Vec<V>, changes: &[V]) -> Result<Vec<V>> {
    let mut pos = HashMap::new();
    for (i, row) in rows.iter_mut().enumerate() {
        let id = s(&row["candidate_id"]);
        if id.is_empty() || pos.insert(id.to_owned(), i).is_some() {
            return Err("invalid or duplicate candidate");
        }
        if s(&row["status"]).is_empty() {
            row["status"] = "needs_review".into()
        }
        if row["status"] != "needs_review" {
            return Err("unreviewed base status");
        }
        row["updated_at"] = s(&row["created_at"]).into();
        row["last_action"] = "proposed".into();
        row["last_actor"] = s(&row["actor"]).into();
        row["last_reason"] = "".into();
    }
    let mut requests = HashSet::new();
    for t in changes {
        if let Some(id) = t["request_id"].as_str()
            && !requests.insert(id)
        {
            return Err("ambiguous request id");
        }
        let i = *pos.get(s(&t["candidate_id"])).ok_or("orphan transition")?;
        apply(&mut rows[i], t)?;
    }
    Ok(rows)
}
fn id(hyphen: bool) -> Result<String> {
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(|_| "uuid")?;
    b[6] = (b[6] & 15) | 0x40;
    b[8] = (b[8] & 63) | 0x80;
    let h = format!("{:032x}", u128::from_be_bytes(b));
    if !hyphen {
        return Ok(h);
    }
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ))
}
impl Store {
    pub fn effective(&self) -> Result<Vec<V>> {
        let _lock = self.lock(LOCK)?;
        replay(self.load(DATA)?, &self.load(HISTORY)?)
    }
    pub fn list(&self, status: &str, limit: usize) -> Result<Vec<V>> {
        let mut rows = self.effective()?;
        rows.retain(|r| status.is_empty() || r["status"] == status);
        rows.sort_by(|a, b| s(&b["updated_at"]).cmp(s(&a["updated_at"])));
        rows.truncate(limit);
        Ok(rows)
    }
    pub fn propose(&self, raw: &V, actor: &str, at: &str) -> Result<V> {
        epoch(at).ok_or("invalid timestamp")?;
        let _lock = self.lock(LOCK)?;
        let known = replay(self.load(DATA)?, &self.load(HISTORY)?)?;
        let mut row = payload(raw, &known)?;
        let found = known.into_iter().find(|r| {
            r["fingerprint"] == row["fingerprint"]
                && matches!(s(&r["status"]), "approved" | "needs_review")
        });
        if let Some(r) = found {
            return Ok(json!({"ok":true,"changed":false,"candidate":r}));
        }
        row["status"] = "needs_review".into();
        row["actor"] = if actor.trim().is_empty() {
            "memory_curator".into()
        } else {
            norm(&json!(actor), 80).into()
        };
        row["candidate_id"] = format!("brain_{}", id(false)?).into();
        row["created_at"] = at.into();
        let audit = json!({"timestamp":at,"type":"whole_brain_candidate_created","candidate_id":row["candidate_id"],"kind":row["kind"],"actor":row["actor"]});
        self.append(DATA, &row)?;
        let audit_ok = self.append(EVENTS, &audit).is_ok();
        Ok(
            json!({"ok":true,"changed":true,"candidate":row,"audit_ok":audit_ok,"audit_pending":if audit_ok{V::Null}else{audit}}),
        )
    }
    // Caller is the authenticated in-process owner gate, never an agent request.
    pub fn review(&self, cmd: &V, actor: &str, at: &str) -> Result<V> {
        if actor != "owner"
            && !actor
                .strip_prefix("owner_")
                .is_some_and(|role| !role.trim().is_empty())
        {
            return Err("only the owner can review whole-brain knowledge");
        }
        epoch(at).ok_or("invalid timestamp")?;
        let cid = norm(&cmd["candidate_id"], 100);
        let action = norm(&cmd["action"], 40);
        let reason = norm(&cmd["reason"], 500);
        let request = &cmd["request_id"];
        let expect = &cmd["expected_revision"];
        if cid.is_empty() || reason.is_empty() {
            return Err("candidate and reason required");
        }
        if !request.is_null() {
            let valid = s(request).strip_prefix("app_").is_some_and(|v| {
                v.len() == 32
                    && v.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            });
            if !valid {
                return Err("invalid owner request id");
            }
        }
        let command = hash(canonical(&json!([
            cid,
            action,
            reason,
            cmd["patch"],
            actor,
            expect
        ])));
        let _lock = self.lock(LOCK)?;
        let changes = self.load(HISTORY)?;
        let rows = replay(self.load(DATA)?, &changes)?;
        if !request.is_null()
            && let Some(t) = changes.iter().find(|t| t["request_id"] == *request)
        {
            if t["command_hash"] != command {
                return Err("owner request id conflict");
            }
            return Ok(
                json!({"ok":true,"changed":false,"transition":t,"applied_revision":t["result_revision"],"duplicate":true,
                    "audit_ok":null,"audit_readback_required":true}),
            );
        }
        let mut row = rows
            .iter()
            .find(|r| r["candidate_id"] == cid)
            .cloned()
            .ok_or("whole-brain candidate was not found")?;
        if !expect.is_null() && revision(&row) != s(expect) {
            return Ok(
                json!({"ok":false,"error":"owner memory revision conflict","conflict":true}),
            );
        }
        let status = target(&action, s(&row["status"]))?;
        let mut patch = json!({});
        if action == "correct" {
            let mut updated = row.clone();
            merge(&mut updated, &cmd["patch"])?;
            patch = payload(&updated, &rows)?;
        }
        let mut change = json!({"transition_id":id(true)?,"candidate_id":cid,"created_at":at,
        "from_status":row["status"],"to_status":status,"action":action,"reason":reason,
        "actor":norm(&json!(actor),80),"patch":patch});
        apply(&mut row, &change)?;
        if !request.is_null() {
            change["request_id"] = request.clone();
            change["command_hash"] = command.into();
            change["result_revision"] = revision(&row).into();
        }
        let audit = json!({"timestamp":at,"type":"whole_brain_candidate_transitioned","candidate_id":cid,"kind":row["kind"],"action":action,"actor":change["actor"]});
        self.append(HISTORY, &change)?;
        let audit_ok = self.append(EVENTS, &audit).is_ok();
        Ok(
            json!({"ok":true,"changed":true,"candidate":row,"transition":change,"audit_ok":audit_ok,"audit_pending":if audit_ok{V::Null}else{audit}}),
        )
    }
}
struct View {
    version: [Stamp; 2],
    scope: Scope,
    root: PathBuf,
    at: i64,
    until: i64,
    approved_hash: String,
    index: Arc<Index>,
    context: Arc<HashMap<String, V>>,
}
static WARM: Mutex<Option<Arc<View>>> = Mutex::new(None);
fn version(db: &Store) -> Result<[Stamp; 2]> {
    Ok([
        db.version(DATA)?.ok_or("missing candidates")?,
        db.version(HISTORY)?.ok_or("missing transitions")?,
    ])
}
fn project(r: &V) -> Option<Row> {
    if r["status"] != "approved"
        || [
            "revoked",
            "deleted",
            "retracted",
            "provisional",
            "review_needed",
        ]
        .iter()
        .any(|k| r[*k] == true)
        || !r["source_refs"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| !s(&v["ref"]).is_empty()))
    {
        return None;
    }
    let mut row = r.clone();
    for (key, dest, def) in [
        ("valid_from", "valid_from_us", i64::MIN),
        ("expires_at", "expires_us", i64::MAX),
        ("review_after", "review_us", i64::MAX),
    ] {
        row[dest] = date_or(&r[key], def)?.into();
    }
    row["source_type"] = s(&r["source_refs"][0]["type"]).into();
    serde_json::from_value(row).ok()
}
impl Store {
    fn snapshot(&self, scope: Scope) -> Result<Arc<View>> {
        let before = version(self)?;
        let now = now_us();
        if scope == Scope::Owner
            && let Some(v) = WARM.lock().map_err(|_| "cache")?.as_ref()
            && v.root == self.root
            && v.version == before
            && v.scope == scope
            && v.at <= now
            && now < v.until
        {
            return Ok(Arc::clone(v));
        }
        let rows = self.effective()?;
        // A candidate-only append cannot change ranking. Compare the *whole*
        // effective approved view, not a row count or max timestamp. This
        // catches same-length edits, scope changes and backdated revocations.
        let approved_hash = if scope == Scope::Owner {
            let usable: Vec<_> = rows.iter().filter(|r| r["status"] == "approved").collect();
            hash(serde_json::to_vec(&usable).map_err(|_| "projection")?)
        } else {
            String::new()
        };
        if scope == Scope::Owner {
            let mut warm = WARM.lock().map_err(|_| "cache")?;
            if let Some(v) = warm.as_ref()
                && v.root == self.root
                && v.scope == scope
                && v.at <= now
                && now < v.until
                && v.approved_hash == approved_hash
            {
                let result = Arc::new(View {
                    version: before,
                    scope,
                    root: self.root.clone(),
                    at: now,
                    until: v.until,
                    approved_hash,
                    index: v.index.clone(),
                    context: v.context.clone(),
                });
                *warm = Some(result.clone());
                return Ok(result);
            }
        }
        let mut until = i64::MAX;
        let mut ctx = HashMap::new();
        let mut input = Vec::new();
        for r in rows {
            let Some(row) = project(&r) else { continue };
            for when in row.deadlines() {
                if when > now {
                    until = until.min(when)
                }
            }
            if !row.visible(&scope, now) || row.diagnostic() {
                continue;
            }
            ctx.insert(row.candidate_id.clone(),json!({
             "brain_id":row.candidate_id,"kind":row.kind,"title":row.title,"summary":row.summary,
             "confidence":row.confidence,"updated_at":r["updated_at"],"source_refs":r["source_refs"],
             "governance":{"status":"approved","valid_from":s(&r["valid_from"]),"expires_at":s(&r["expires_at"]),
                 "review_after":s(&r["review_after"]),"last_action":r["last_action"],"business_approval":"not_established_by_memory_review"}
        }));
            input.push(row);
        }
        let view = Arc::new(View {
            version: before,
            scope: scope.clone(),
            root: self.root.clone(),
            at: now,
            until,
            approved_hash,
            index: Arc::new(Index::build(input, scope.clone(), now, vec![])?),
            context: Arc::new(ctx),
        });
        if version(self)? != before {
            return Err("snapshot drift");
        }
        if scope == Scope::Owner {
            *WARM.lock().map_err(|_| "cache")? = Some(view.clone());
        }
        Ok(view)
    }
    /// Final eligibility check immediately before handing a private result
    /// to a prompt/voice consumer. Never grant access from a cached packet.
    pub(crate) fn eligible(&self, rows: &[V]) -> Result<bool> {
        if rows.len() > 100 {
            return Err("too many rechecks");
        }
        if rows.is_empty()
            || rows.iter().any(|r| {
                r["domain"] != "whole_brain"
                    || r["record"]["retrieval_signal"]["private_rank"] != true
                    || r["review_needed"] != false
            })
        {
            return Ok(false);
        }
        let before = self.evidence_version()?;
        let view = self.snapshot(Scope::Owner)?;
        let votes = self.votes()?;
        let mut refs = vec![];
        let mut ids = vec![];
        for r in rows {
            let rec = &r["record"];
            let id = s(&rec["brain_id"]);
            let Some(current) = view.context.get(id) else {
                return Ok(false);
            };
            if r["memory_id"] != format!("whole_brain:{id}")
                || !current
                    .as_object()
                    .ok_or("invalid projection")?
                    .iter()
                    .all(|(k, v)| rec[k] == *v)
            {
                return Ok(false);
            }
            let key = s(&r["memory_id"]);
            if ["incorrect", "outdated"]
                .iter()
                .any(|k| votes[key][k].as_u64().unwrap_or(0) > 0)
            {
                return Ok(false);
            }
            refs.push(key);
            ids.push(json!({"domain":"whole_brain","memory_id":key}));
        }
        let signals =
            self.annotate(&json!({"ranked":ids,"authorized":refs,"domains":["whole_brain"]}))?;
        if !signals.is_null()
            && signals["signals"]
                .as_array()
                .ok_or("missing signals")?
                .iter()
                .any(|r| r["hold"] != false)
        {
            return Ok(false);
        }
        let _read = self.lock(LOCK)?;
        let now = now_us();
        Ok(now >= view.at
            && now < view.until
            && version(self)? == view.version
            && self.evidence_version()? == before)
    }
    pub fn context(&self, scope: Scope, q: &str, k: usize) -> Result<Vec<V>> {
        if q.chars().count() > 800 || k > 100 {
            return Err("request bounds");
        }
        let view = self.snapshot(scope)?;
        let mut out = vec![];
        for h in view.index.query(q, k) {
            let mut record = view.context.get(&h.id).ok_or("bad projection")?.clone();
            record["retrieval_signal"] = json!({"mode":"rust_native","rust_preselect":true,"lexical":h.lexical,
           "bm25f":h.bm25f,"concepts":h.concepts,"score":h.score,"matched_intent":h.matched_intent,
           "private_rank":view.scope==Scope::Owner});
            out.push(record);
        }
        // Linearize under the SAME lock as the prior writer, including on warm hits.
        let _read = self.lock(LOCK)?;
        let end = now_us();
        if version(self)? != view.version || end < view.at || end >= view.until {
            return Err("snapshot drift");
        }
        Ok(out)
    }
}
