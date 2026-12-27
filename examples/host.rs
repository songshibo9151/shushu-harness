//! One synthetic host. Connect a journal, a scoped index, a U rule and a
//! duplicate-delivery decision. No network, credentials or live transport.
use serde::Deserialize;
use serde_json::{Value, json};
use shushu::{Event, Role, journal::Journal};
use shushu_harness::{Choice, Previous, PriorPhase, Purpose, reserve};
use shushu_memory::{Index, Row, Scope};
use std::collections::BTreeSet;

const LOG: &str = include_str!("../samples/host.jsonl");
const RULE: &str = include_str!("../experiments/02-renewal/03-分别判断.u");

#[derive(Deserialize)]
struct Catalog {
    rows: Vec<Row>,
}

fn references(log: &Journal, now: u64, scope: Scope, opt_in: bool) -> BTreeSet<String> {
    // This host supplies the audience and a fixed synthetic clock. The store's
    // clock uses microseconds, while this fixture's journal uses seconds.
    let catalog: Catalog = serde_json::from_str(include_str!("../samples/room.json")).unwrap();
    let index = Index::build(
        catalog.rows,
        scope,
        i64::try_from(now).unwrap() * 1_000_000,
        vec![],
    )
    .unwrap();
    let matches = index.query("果园验收", 6);
    let allowed: BTreeSet<_> = matches
        .iter()
        .filter(|r| !r.review_needed)
        .map(|r| r.id.as_str())
        .collect();
    let tags = ["delivery".parse().unwrap()];
    let approved = log.state().recall(now, &tags, opt_in, 6).unwrap();
    // The journal's references are private to the host. Expose only permitted
    // references. A ranked row by itself cannot introduce a new reference.
    approved
        .into_iter()
        .map(|h| h.source.to_string())
        .filter(|s| allowed.contains(s.as_str()))
        .collect()
}

fn rule(current: &str, same_scope: bool, idea: bool) -> (bool, bool) {
    let program = ulang::parse(RULE).unwrap();
    let engine = ulang::compile(&program).unwrap();
    let mut cache = ulang::runtime::Cache::new(&[], &program.spec.texts);
    let choice = program
        .spec
        .texts
        .iter()
        .position(|s| s == current)
        .unwrap() as i64;
    // The saved snapshot at event 14 granted the operation in every case.
    let out = engine
        .step(
            &mut cache,
            &[1, choice, i64::from(same_scope), i64::from(idea)],
        )
        .unwrap();
    assert_eq!(out.status, 0);
    assert_eq!(program.spec.outputs[0].name, "可发布新稿");
    assert_eq!(program.spec.outputs[1].name, "可提示灵感");
    (out.values[0] == 1, out.values[1] == 1)
}

fn replay(n: usize) -> Journal {
    let mut journal = Journal::default();
    for (i, row) in LOG.lines().take(n).enumerate() {
        // These assignments are fixed by the fixture host, never by model output.
        let via = match i + 1 {
            1 | 8 | 10 | 12 | 13 | 14 | 15 | 16 => Role::Human,
            5 | 7 => Role::Witness,
            2 | 3 | 4 | 6 | 9 | 11 => Role::Agent,
            _ => unreachable!(),
        };
        let event: Event = serde_json::from_str(row).unwrap();
        let pin = journal.head().to_owned();
        journal.step(via, &pin, &event).unwrap();
    }
    journal
}

struct Scenario {
    name: &'static str,
    prefix: usize,
    at: u64,
    // An external decision and delivery record independent of the draft.
    decision: &'static str,
    same_scope: bool,
    opt_in: bool,
    unknown: bool,
}

fn run(case: Scenario) -> Value {
    let mut log = replay(case.prefix);
    let current_head = log.head().to_owned();
    let refs = references(&log, case.at, Scope::Room("orchard".into()), case.opt_in);
    let (may_publish, may_recall) =
        rule(case.decision, case.same_scope, refs.contains("room-note"));
    let prior = case.unknown.then_some(Previous {
        same_result: true,
        same_binding: Some(true),
        purpose: Purpose::Answer,
        phase: PriorPhase::Unknown,
    });
    let slot = reserve(Purpose::Answer, prior.as_slice());
    // Model the intersection of three decisions. Even the policy saying
    // "yes" cannot bypass a journal revocation, expiry or an unresolved send.
    let outcome = if !may_publish {
        "policy_stop"
    } else if slot != Choice::Reserve {
        "reconcile"
    } else {
        let attempt: Event = serde_json::from_value(json!({
            "id":"attempt","at":case.at,"role":"agent",
            "action":{"type":"reserve","task":"brief1","effect":"publish-draft",
                      "grant":if case.prefix==16 {"renew"} else {"permit"}}
        }))
        .unwrap();
        match log.step(Role::Agent, &current_head, &attempt) {
            Ok(()) => "reserved_locally",
            Err("invalid authority") => "journal_stop",
            Err(other) => panic!("unexpected failure {other}"),
        }
    };
    assert_eq!(log.head() != current_head, outcome == "reserved_locally");
    json!({"case":case.name,"references":refs,"idea_is_lead_only":may_recall,
           "decision":outcome,"outbound_actions":0})
}

fn cases() -> Vec<Value> {
    // Independent branches. Each begins at a documented historical prefix.
    let configs = [
        (
            "withdrawn",
            15,
            17,
            "已撤回",
            true,
            true,
            false,
            "policy_stop",
        ),
        (
            "unknown-grant",
            15,
            17,
            "未知",
            true,
            true,
            false,
            "policy_stop",
        ),
        (
            "stale-permission-feed",
            15,
            17,
            "有效",
            true,
            true,
            false,
            "journal_stop",
        ),
        (
            "new-scope",
            16,
            17,
            "有效",
            false,
            true,
            false,
            "policy_stop",
        ),
        (
            "unknown-delivery",
            16,
            17,
            "有效",
            true,
            true,
            true,
            "reconcile",
        ),
        (
            "expired-grant",
            16,
            30,
            "有效",
            true,
            true,
            false,
            "journal_stop",
        ),
        (
            "fresh-grant-without-idea",
            16,
            17,
            "有效",
            true,
            false,
            false,
            "reserved_locally",
        ),
    ];
    configs
        .into_iter()
        .map(
            |(name, prefix, at, decision, same_scope, opt_in, unknown, want)| {
                let result = run(Scenario {
                    name,
                    prefix,
                    at,
                    decision,
                    same_scope,
                    opt_in,
                    unknown,
                });
                assert_eq!(result["decision"], want);
                assert_eq!(result["idea_is_lead_only"], opt_in);
                assert_eq!(
                    result["references"],
                    if opt_in {
                        json!(["public-note", "room-note"])
                    } else {
                        json!(["public-note"])
                    }
                );
                result
            },
        )
        .collect()
}

fn main() {
    println!("{}", json!(cases()));
}

#[test]
fn four_components_enforce_the_intersection() {
    assert_eq!(cases().len(), 7);
}

#[test]
fn a_room_lead_does_not_follow_a_public_query() {
    let log = replay(16);
    for scope in [Scope::Room("harbor".into()), Scope::Public] {
        assert_eq!(
            references(&log, 17, scope, true),
            BTreeSet::from(["public-note".to_owned()])
        );
    }
    assert!(references(&log, 200, Scope::Room("orchard".into()), true).is_empty());
}
