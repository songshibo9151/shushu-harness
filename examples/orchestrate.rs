//! One synthetic host, three jobs and one promise. No model, IO adapter or grant.
//! The coordinator routes work, the producer proposes, the witness recomputes.
//! A caller may simulate human acceptance separately. No real person is represented.
use serde::Serialize;
use serde_json::{Value, json};
use shushu::{Event, Role, journal::Journal};
use std::{env, fmt::Write};

const RULE: &str = include_str!("../experiments/02-renewal/03-分别判断.u");
const COVENANT: &str = include_str!("../samples/covenant.json");
const CURRENT: [&str; 3] = ["有效", "已撤回", "未知"];

#[derive(Clone, Copy)]
struct Worker {
    id: &'static str,
    ready: bool,
    produce: bool,
    review: bool,
}

const ROSTER: &[Worker] = &[
    Worker {
        id: "editor",
        ready: true,
        produce: true,
        review: true,
    },
    Worker {
        id: "review",
        ready: true,
        produce: false,
        review: true,
    },
];

// Host-controlled identities. A worker cannot appoint itself as its own witness.
fn assign(roster: &[Worker]) -> Result<(&'static str, &'static str), &'static str> {
    for p in roster.iter().filter(|w| w.ready && w.produce) {
        if let Some(w) = roster.iter().find(|w| w.ready && w.review && w.id != p.id) {
            return Ok((p.id, w.id));
        }
    }
    Err("no distinct producer and witness")
}

#[derive(Clone, Copy)]
struct Case {
    past: bool,
    now: usize,
    same_scope: bool,
    may_recall: bool,
}

impl Case {
    // Same four positions as the lab's share links.
    fn parse(key: &str) -> Option<Self> {
        let [
            past @ b'0'..=b'1',
            now @ b'0'..=b'2',
            scope @ b'0'..=b'1',
            recall @ b'0'..=b'1',
        ] = *key.as_bytes()
        else {
            return None;
        };
        Some(Self {
            past: past == b'1',
            now: usize::from(now - b'0'),
            same_scope: scope == b'1',
            may_recall: recall == b'1',
        })
    }
    fn key(self) -> String {
        format!(
            "{}{}{}{}",
            self.past as u8, self.now, self.same_scope as u8, self.may_recall as u8
        )
    }
    // Deliberate negative control. Its output must be checked before use.
    fn snapshot_claim(self) -> Answer {
        Answer {
            publish: self.past && self.same_scope,
            recall: self.may_recall,
        }
    }
    // The corrected producer evaluates the public U 0.5 source.
    fn produce(self) -> Answer {
        let program = ulang::parse(RULE).unwrap();
        let spec = &program.spec;
        let engine = ulang::compile(&program).unwrap();
        let mut cache = ulang::runtime::Cache::new(&[], &spec.texts);
        let decision = spec
            .texts
            .iter()
            .position(|s| s == CURRENT[self.now])
            .unwrap();
        let input = [
            self.past as i64,
            decision as i64,
            self.same_scope as i64,
            self.may_recall as i64,
        ];
        let result = engine.step(&mut cache, &input).unwrap();
        assert_eq!(result.status, 0);
        assert_eq!(spec.outputs[0].name, "可发布新稿");
        assert_eq!(spec.outputs[1].name, "可提示灵感");
        Answer {
            publish: result.values[0] == 1,
            recall: result.values[1] == 1,
        }
    }
    // Separate implementation. The host supplies the current facts to both sides.
    fn inspect(self, draft: Answer, raw: bool) -> (bool, bool) {
        let expected = match CURRENT[self.now] {
            "有效" => self.same_scope,
            _ => false,
        };
        (
            draft.publish == expected && draft.recall == self.may_recall,
            !raw,
        )
    }
}

fn cases() -> impl Iterator<Item = Case> {
    (0..24).map(|n| Case {
        past: n >= 12,
        now: (n / 4) % 3,
        same_scope: n & 2 != 0,
        may_recall: n & 1 != 0,
    })
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
struct Answer {
    publish: bool,
    recall: bool,
}

#[derive(Default)]
struct Run {
    journal: Journal,
    trace: Vec<Value>,
}

impl Run {
    fn record(&mut self, via: Role, id: &str, action: Value) -> shushu::Result<()> {
        let event: Event = serde_json::from_value(json!({
            "id": id, "role": via, "at": self.trace.len() + 1, "action": action
        }))
        .map_err(|_| "invalid fixture")?;
        let head = self.journal.head().to_owned();
        self.journal.step(via, &head, &event)?;
        self.trace.push(json!({"event": event, "phase": self.journal.state().view()["tasks"]["today"]["phase"]}));
        Ok(())
    }
    fn offer(&mut self, submission: &str, artifact: &str) -> shushu::Result<()> {
        self.record(
            Role::Agent,
            submission,
            json!({
                "type":"submit","task":"today","revision":"today","artifact":artifact
            }),
        )
    }
    fn inspect(
        &mut self,
        submission: &str,
        inspection: &str,
        checks: (bool, bool),
    ) -> shushu::Result<()> {
        self.record(
            Role::Witness,
            inspection,
            json!({
                "type":"inspect","task":"today","submission":submission,
                "goal_ok":checks.0,"system_ok":checks.1,"evidence":format!("check-{submission}")
            }),
        )
    }
}

fn replay(input: Case, raw: bool, accept: bool, roster: &[Worker]) -> shushu::Result<Value> {
    let (producer, witness) = assign(roster)?;
    let covenant: Value = serde_json::from_str(COVENANT).unwrap();
    let mut run = Run::default();
    run.record(
        Role::Human,
        "today",
        json!({"type":"open",
            "goal":"two-decisions", "criterion":covenant["core_commitments"][0]["id"],
            "boundary":covenant["protected_boundaries"][0]
        }),
    )?;
    let first = input.snapshot_claim();
    run.offer("s1", "snapshot-claim")?;
    let checks = input.inspect(first, raw);
    run.inspect("s1", "i1", checks)?;
    // The pause names an exact next action. The journal rejects stale checkpoints.
    let (inspection, result) = if checks == (true, true) {
        ("i1", first)
    } else {
        run.record(
            Role::Agent,
            "pause",
            json!({
                "type":"pause","task":"today","revision":"today",
                "checkpoint":"review1","next":"recompute-without-material"
            }),
        )?;
        run.record(
            Role::Agent,
            "resume",
            json!({"type":"resume","task":"today","pause":"pause"}),
        )?;
        let repair = input.produce();
        run.offer("s2", "two-decisions-only")?;
        let again = input.inspect(repair, false);
        run.inspect("s2", "i2", again)?;
        if again != (true, true) {
            return Err("repair failed, stop for human review");
        }
        ("i2", repair)
    };
    if accept {
        run.record(
            Role::Human,
            "accept",
            json!({"type":"accept","task":"today","inspection":inspection}),
        )?;
        run.record(
            Role::Agent,
            "lesson",
            json!({
                "type":"propose","kind":"lesson","source":"separate-current-permissions",
                "tags":["decision"],"until":32,"acceptance":"accept"
            }),
        )?;
    }
    let state = run.journal.state().view();
    Ok(json!({
        "synthetic":true, "case":input.key(), "covenant":covenant["covenant_id"],
        "version":covenant["version"], "owner":"coordinator","producer":producer,"witness":witness,
        "first": first, "raw_flag":raw, "result":result, "trace":run.trace,
        "phase":state["tasks"]["today"]["phase"], "lesson":state["memories"]["lesson"],
        "external_actions":0
    }))
}

// Output captured from the public native example must match this byte for byte.
fn reference() -> String {
    let mut text = String::new();
    for (i, input) in cases().enumerate() {
        let reply = input.produce();
        assert_eq!(input.inspect(reply, false), (true, true));
        writeln!(
            text,
            "例 {}\n沿用旧决定 {}\n可发独立新稿 {}\n可提示旧灵感 {}",
            i + 1,
            input.snapshot_claim().publish as u8,
            reply.publish as u8,
            reply.recall as u8
        )
        .unwrap();
    }
    text
}

// The browser reads fixed observations. It neither grants authority nor runs U.
fn web() -> Value {
    assert_eq!(reference(), include_str!("../samples/u08-choices.txt"));
    let trace = |c, raw| {
        let report = replay(c, raw, true, ROSTER).unwrap();
        let events = report["trace"].as_array().unwrap();
        let check = &events[2]["event"]["action"];
        json!({
            "goal":check["goal_ok"], "boundary":check["system_ok"],
            "phases":events.iter().map(|e|e["phase"].as_str().unwrap()).collect::<Vec<_>>(),
            "result":report["result"], "lesson":report["lesson"],
        })
    };
    let rows: Vec<_> = cases()
        .map(|c| {
            json!({
                "key":c.key(),"first":c.snapshot_claim(),
                "clean":trace(c,false),"raw":trace(c,true)
            })
        })
        .collect();
    json!(rows)
}

fn main() {
    let mut args = env::args().skip(1);
    let mut key = "1111".to_owned();
    let mut raw = false;
    let mut accept = false;
    let mut roster = ROSTER;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--web" => {
                println!("const shushuRelay = {};", web());
                return;
            }
            "--reference" => {
                print!("{}", reference());
                return;
            }
            "--case" => key = args.next().unwrap_or_default(),
            "--raw" => raw = true,
            "--accept" => accept = true,
            "--no-witness" => roster = &ROSTER[..1],
            _ => {
                eprintln!(
                    "Use --case 1111 [--raw] [--accept] [--no-witness] or --reference or --web"
                );
                std::process::exit(2);
            }
        }
    }
    let Some(input) = Case::parse(&key) else {
        eprintln!("Expected a lab key such as 1111 or 0010");
        std::process::exit(2);
    };
    match replay(input, raw, accept, roster) {
        Ok(output) => println!("{}", serde_json::to_string_pretty(&output).unwrap()),
        Err(reason) => {
            eprintln!("{reason}");
            std::process::exit(3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assignment_skips_busy_roles_and_forbids_self_review() {
        let single = ROSTER[0];
        let busy = Worker {
            ready: false,
            ..ROSTER[1]
        };
        let alternate = Worker {
            id: "backup",
            ..ROSTER[1]
        };
        assert_eq!(assign(&[single, busy, alternate]), Ok(("editor", "backup")));
        assert!(assign(&[single, single]).is_err());
        assert!(assign(&[single, busy]).is_err());
        assert!(replay(Case::parse("1111").unwrap(), false, true, &[single]).is_err());
    }

    #[test]
    fn both_versions_match_on_independent_drafts() {
        assert_eq!(reference(), include_str!("../samples/u08-choices.txt"));
        let mut errors = [0, 0];
        for case in cases() {
            let stale = case.snapshot_claim();
            let checked = case.produce();
            if stale.publish != checked.publish {
                errors[usize::from(checked.publish)] += 1;
            }
            assert_eq!(case.inspect(checked, false), (true, true));
            assert_eq!(
                case.inspect(
                    Answer {
                        recall: !checked.recall,
                        ..checked
                    },
                    false
                ),
                (false, true)
            );
        }
        assert_eq!(errors, [4, 2]);
    }

    #[test]
    fn only_the_final_review_can_be_accepted() {
        let mut run = Run::default();
        run.record(Role::Human,"today",json!({"type":"open","goal":"two-decisions","criterion":"listen-again","boundary":"no-raw-material"})).unwrap();
        run.offer("s1", "first").unwrap();
        let head = run.journal.head().to_owned();
        let attempt = json!({"type":"inspect","task":"today","submission":"s1","goal_ok":true,"system_ok":true,"evidence":"self"});
        assert_eq!(
            run.record(Role::Agent, "self", attempt),
            Err("role mismatch")
        );
        assert_eq!(run.journal.head(), head);
        run.inspect("s1", "i1", (true, false)).unwrap();
        let stale = json!({"type":"accept","task":"today","inspection":"i1"});
        assert!(run.record(Role::Human, "premature", stale.clone()).is_err());
        run.offer("s2", "second").unwrap();
        assert_eq!(
            run.inspect("s1", "i2", (true, true)),
            Err("stale submission")
        );
        run.inspect("s2", "i2", (true, true)).unwrap();
        assert!(run.record(Role::Human, "old", stale).is_err());
        run.record(
            Role::Human,
            "yes",
            json!({"type":"accept","task":"today","inspection":"i2"}),
        )
        .unwrap();
        assert!(run.journal.state().view()["tasks"]["today"]["grant"].is_null());
    }

    #[test]
    fn route_every_case_through_review_before_optional_acceptance() {
        let mut seen = std::collections::BTreeSet::new();
        for c in cases() {
            let key = c.key();
            assert!(seen.insert(key.clone()));
            assert_eq!(Case::parse(&key).unwrap().key(), key);
            for raw in [false, true] {
                let repaired = raw || c.snapshot_claim() != c.produce();
                for accept in [false, true] {
                    let r = replay(c, raw, accept, ROSTER).unwrap();
                    let phases: Vec<_> = r["trace"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v["phase"].as_str().unwrap())
                        .collect();
                    assert_eq!(phases.contains(&"rework"), repaired);
                    assert_eq!(phases.contains(&"paused"), repaired);
                    assert_eq!(phases.iter().filter(|&&p| p == "verified").count(), 1);
                    assert_eq!(r["phase"], if accept { "accepted" } else { "verified" });
                    assert_eq!(
                        r["lesson"],
                        if accept {
                            json!("candidate")
                        } else {
                            Value::Null
                        }
                    );
                    assert_eq!(r["result"], json!(c.produce()));
                    assert_eq!(r["external_actions"], 0);
                }
            }
        }
        assert_eq!(seen.len(), 24);
        for bad in ["", "100", "11111", "1310", "0021", "0012", "\u{00e9}10"] {
            assert!(Case::parse(bad).is_none());
        }
    }
}
