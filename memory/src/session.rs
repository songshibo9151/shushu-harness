//! Trusted host adapter for one *reviewed* memory. No query endpoint, credentials,
//! long-lived permissions or pre-authorized role supplied by a request.
use crate::{Scope, contract::*, dispatch, intent::intent, store::*};
use serde_json::{Value as V, json};
use std::io::Read;

const AGENTS: &str = "durable_state/memory_center/agent_registry.json";
const DOMAINS: &str = "durable_state/memory_center/domain_registry.json";

#[derive(Clone, Copy)]
pub enum Host {
    WeChatDirect,
    LocalVoice,
    WorkBuddy,
}
impl Host {
    fn role(self) -> &'static str {
        match self {
            Host::WeChatDirect => "brain_provider",
            Host::LocalVoice => "voice_context_broker",
            Host::WorkBuddy => "workbuddy-agent",
        }
    }
}
fn registry(store: &Store, path: &str) -> Result<V> {
    let mut data = Vec::new();
    store
        .open(path, false, false)?
        .take(512 * 1024 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "unavailable registry")?;
    if data.len() > 512 * 1024 {
        return Err("oversized registry");
    }
    serde_json::from_slice(&data).map_err(|_| "invalid registry")
}
fn roles(db: &Store, host: Host) -> Result<(V, V)> {
    let agent = &registry(db, AGENTS)?["agents"][host.role()];
    let domains = registry(db, DOMAINS)?;
    if agent["owner_context"] != true
        || agent["gateway_consumer"] != true
        || !matches!(
            s(&agent["memory_role"]),
            "consumer" | "consumer_and_candidate_producer"
        )
        || !domains["domains"]["whole_brain"].is_object()
        || !agent["read_domains"]
            .as_array()
            .is_some_and(|a| a.iter().any(|d| d == "whole_brain"))
        || agent.get("enabled").is_some_and(|f| f != true)
    {
        return Err("registry denies host");
    }
    Ok((agent.clone(), domains))
}

#[derive(PartialEq)]
struct Marks([Stamp; 4], [Option<Stamp>; 2]);
fn marks(db: &Store) -> Result<Marks> {
    let stamp = |p| db.version(p)?.ok_or("required source missing");
    let ev = db.evidence_version()?;
    if ev.iter().any(Option::is_none) {
        return Err("incomplete evidence");
    }
    Ok(Marks(
        [
            stamp(AGENTS)?,
            stamp(DOMAINS)?,
            stamp(DATA)?,
            stamp(HISTORY)?,
        ],
        ev,
    ))
}

/// Strictly metadata-only. Even a successful preflight is never a grant.
pub fn preflight(db: &Store, host: Host) -> Result<()> {
    let a = marks(db)?;
    roles(db, host)?;
    if marks(db)? != a {
        return Err("preflight drift");
    }
    Ok(())
}

/// The platform supplies a non-serializable, revocable host check. No caller may
/// convert an old receipt or a user's claim of ownership into this function.
pub fn reviewed(
    db: &Store,
    host: Host,
    q: &str,
    mut live: impl FnMut() -> bool,
) -> Result<Option<V>> {
    let mut gate = || {
        if live() {
            Ok(())
        } else {
            Err("host no longer active")
        }
    };
    gate()?;
    if intent(q) != "reviewed" {
        return Ok(None);
    }
    let rev = marks(db)?;
    let (agent, registry) = roles(db, host)?;
    let route = dispatch::route(
        &json!({"agent":agent,"owner":true,"query":q,"requested":["whole_brain"]}),
    )?;
    if route["allowed"] != json!(["whole_brain"]) {
        return Err("not allowed");
    }
    gate()?;
    let result = db.context(Scope::Owner, q, 6)?;
    gate()?;
    let ids: Vec<_> = result
        .iter()
        .map(|r| format!("whole_brain:{}", s(&r["brain_id"])))
        .collect();
    let mut rows = dispatch::rank(&json!({"query":q,"domains":{"whole_brain":result},
                                         "registry":registry,"limit":6,"feedback":db.votes()?}))?;
    gate()?;
    let ev = db.annotate(&json!({"ranked":rows,"authorized":ids,"domains":["whole_brain"]}))?;
    let signals = ev["signals"].as_array().ok_or("graph unavailable")?;
    let items = rows.as_array_mut().ok_or("bad rankings")?;
    if signals.len() != items.len() {
        return Err("graph mismatch");
    }
    for (r, e) in items.iter_mut().zip(signals) {
        if r["memory_id"] != e["id"] {
            return Err("graph mismatched evidence");
        }
        r["neural_signals"] = e["signal"].clone();
        if e["hold"] != false {
            r["review_needed"] = true.into()
        }
    }
    gate()?;
    let pick = dispatch::pick(&json!({"query":q,"rows":rows}))?;
    let Some(i) = pick.as_u64() else {
        return Ok(None);
    };
    let row = &rows[i as usize];
    gate()?;
    if !db.eligible(std::slice::from_ref(row))? {
        return Err("stale evidence");
    }
    gate()?;
    if marks(db)? != rev {
        return Err("source changed");
    }
    Ok(Some(row.clone()))
}
