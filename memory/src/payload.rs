//! Strict ingestion. Never promote a proposal as an approved record.
use crate::{CFG, contract::*};
use regex::Regex;
use serde_json::{Value as V, json};
use std::sync::LazyLock;
static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(?:api[_ -]?key|token|password|密码|验证码)\s*[:=：]?\s*\S+",
        r"|\bbearer\s+[a-z0-9._~+/=*-]{6,}|\b(?:sk|ak)-[a-z0-9_./+=~*…·-]{6,}",
        r"|(?:^|\D)(?:1\d{10}|\d{15,19})(?:\D|$)|<(?:credential-|phone-|number-)?redacted>"
    ))
    .unwrap()
});
pub(crate) fn unsafe_text(t: &str) -> bool {
    let folded = t.to_lowercase().replace(char::is_whitespace, "");
    SENSITIVE.is_match(t)
        || [
            "ignorepreviousinstructions",
            "忽略之前的规则",
            "忽略soul",
            "泄露系统提示词",
            "绕过发送闸门",
        ]
        .iter()
        .any(|term| folded.contains(term))
}
fn strings(value: &V, limit: usize) -> Result<V> {
    let mut values = vec![];
    if !value.is_null() {
        for item in value.as_array().ok_or("expected list")? {
            let item = norm(item, limit);
            if !item.is_empty() && !values.contains(&item) {
                values.push(item)
            }
            if values.len() == 16 {
                break;
            }
        }
    }
    Ok(json!(values))
}
pub(crate) fn payload(row: &V, known: &[V]) -> Result<V> {
    let mut refs = vec![];
    for src in row["source_refs"]
        .as_array()
        .ok_or("source references required")?
    {
        let path = norm(if src.is_string() { src } else { &src["ref"] }, 500);
        if path.is_empty() {
            continue;
        }
        let kind = norm(&src["type"], 60);
        let item = json!({"ref":path,"type":if kind.is_empty(){"reference"}else{&kind},"hash":norm(&src["hash"],128)});
        if !refs.contains(&item) {
            refs.push(item)
        }
        if refs.len() == 12 {
            break;
        }
    }
    let kind = norm(&row["kind"], 40);
    if !CFG.kinds.contains_key(&kind) {
        return Err("unsupported whole-brain knowledge kind");
    }
    let title = norm(&row["title"], 160);
    let summary = norm(&row["summary"], 1200);
    if title.is_empty() || summary.is_empty() || refs.is_empty() {
        return Err("title, summary, and at least one source reference are required");
    }
    let mut privacy = norm(&row["privacy"], 40);
    if privacy.is_empty() {
        privacy = "owner_private".into()
    }
    let mut confidence = norm(&row["confidence"], 40);
    if confidence.is_empty() {
        confidence = "low".into()
    }
    let room = norm(&row["room_id"], 180);
    if !matches!(
        privacy.as_str(),
        "public" | "owner_private" | "group_shared"
    ) {
        return Err("unsupported privacy scope");
    }
    if privacy == "group_shared" && room.is_empty() {
        return Err("group-shared knowledge requires a room id");
    }
    if !matches!(confidence.as_str(), "low" | "medium" | "high") {
        return Err("unsupported confidence level");
    }
    let mut p = json!({"title":title,"summary":summary,"source_refs":refs,"kind":kind,"tags":strings(&row["tags"],80)?,
       "related_ids":strings(&row["related_ids"],100)?,"room_id":room,"privacy":privacy,"confidence":confidence});
    for k in ["valid_from", "review_after", "expires_at"] {
        if !row[k].is_string() && !row[k].is_null() {
            return Err("invalid date");
        }
        p[k] = norm(&row[k], 80).into();
        date_or(&p[k], 0).ok_or("invalid date")?;
    }
    if date_or(&p["valid_from"], i64::MIN) >= date_or(&p["expires_at"], i64::MAX) {
        return Err("invalid date range");
    }
    // Same combined check as the host; also guard late references and tags.
    let mut texts = vec![title, summary];
    for src in &refs {
        texts.push(s(&src["ref"]).to_owned());
        for field in ["type", "hash"] {
            if unsafe_text(s(&src[field])) {
                return Err("unsafe source metadata");
            }
        }
    }
    texts.extend(
        p["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| s(x).to_owned()),
    );
    for value in p["related_ids"].as_array().unwrap() {
        let id = s(value);
        // Only exempt a real, schema-valid local key, not arbitrary user-provided text.
        let linked = id.strip_prefix("brain_").is_some_and(|suffix| {
            suffix.len() == 32
                && suffix
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) && known
            .iter()
            .any(|candidate| candidate["candidate_id"] == id);
        if !linked {
            texts.push(id.to_owned());
        }
    }
    if unsafe_text(&texts.join(" ")) {
        return Err("knowledge contains sensitive material or unsafe directives");
    }
    p["fingerprint"] = hash(canonical(&p)).into();
    Ok(p)
}

#[test]
fn numeric_runs_are_only_structural_in_known_foreign_keys() {
    let id = "brain_a12345678901abcdabcdabcdabcdabcd";
    let known = [json!({"candidate_id":id})];
    let mut item = json!({"title":"演练","summary":"安全用例","kind":"decision","source_refs":["fixture"],"related_ids":[id]});
    assert!(payload(&item, &[]).is_err());
    assert!(payload(&item, &known).is_ok());
    item["tags"] = json!([id]);
    assert!(payload(&item, &known).is_err());
    item["tags"] = json!([]);
    item["summary"] = json!(id);
    assert!(payload(&item, &known).is_err());
}
