use serde_json::{Value, json};
use shushu::{
    Action, Event, Role,
    journal::{Journal, parse_tags},
};

const FLOW: &str = include_str!("../samples/journey.jsonl");
const POLICY: &str = include_str!("../samples/policy.jsonl");
fn at(s: &str, n: usize) -> Journal {
    let text: String = s.split_inclusive('\n').take(n).collect();
    Journal::replay(text.as_bytes()).unwrap()
}
fn e(id: &str, action: Value) -> Event {
    let action: Action = serde_json::from_value(action).unwrap();
    Event {
        id: id.parse().unwrap(),
        at: 16,
        role: action.role(),
        action,
    }
}
fn ok(j: &mut Journal, e: Event) {
    let prev = j.head().to_string();
    j.step(e.role, &prev, &e).unwrap();
    assert_ne!(j.head(), prev);
}
fn no(j: &mut Journal, e: Event, expected: &str) {
    let before = j.view();
    let prev = j.head().to_string();
    assert_eq!(j.step(e.role, &prev, &e), Err(expected));
    assert_eq!(before, j.view());
}
fn reserve(id: &str, grant: &str) -> Event {
    e(
        id,
        json!({"type":"reserve","task":"brief1","grant":grant,"effect":"print"}),
    )
}
fn settle(id: &str, deliver: bool) -> Event {
    e(
        id,
        json!({"type":"settle","task":"brief1","reservation":"slot","receipt":"proof","delivered":deliver}),
    )
}
fn permit(id: &str) -> Event {
    e(
        id,
        json!({"type":"grant","task":"brief1","acceptance":"accept1","effect":"print","until":42}),
    )
}

#[test]
fn fixed_vectors_and_clock() {
    let mut j = at(FLOW, 15);
    assert_eq!(
        j.head(),
        "243678e2da92994789b72e5dac144ce94f5686187341b7858dfa50644ba58c9e"
    );
    no(&mut j, reserve("old", "permit"), "invalid authority");
    let mut old = permit("fresh");
    old.at = 9;
    no(&mut j, old, "clock regression");
    let mis = permit("auth");
    let trusted_head = j.head().to_string();
    assert_eq!(
        j.step(Role::Agent, &trusted_head, &mis),
        Err("role mismatch")
    );
    assert_eq!(
        j.step(Role::Human, "root", &mis),
        Err("head mismatch: reload the trusted checkpoint")
    );
    no(&mut j, permit("withdraw"), "duplicate id");
}

#[test]
fn contracts_and_checkpoints_are_versioned() {
    let mut j = at(FLOW, 2);
    no(
        &mut j,
        e("r", json!({"type":"resume","task":"brief1","pause":"p0"})),
        "stale checkpoint",
    );
    ok(
        &mut j,
        e(
            "rev",
            json!({"type":"amend","task":"brief1","goal":"v2","criterion":"real","boundary":"private","reason":"new-brief"}),
        ),
    );
    no(
        &mut j,
        e("rr", json!({"type":"resume","task":"brief1","pause":"p1"})),
        "stale checkpoint",
    );
    no(
        &mut j,
        e(
            "rs",
            json!({"type":"submit","task":"brief1","revision":"brief1","artifact":"new"}),
        ),
        "stale agreement",
    );
    ok(
        &mut j,
        e(
            "cx",
            json!({"type":"cancel","task":"brief1","reason":"withdrawn"}),
        ),
    );
    no(
        &mut j,
        e(
            "rx",
            json!({"type":"submit","task":"brief1","revision":"rev","artifact":"new"}),
        ),
        "task is not working",
    );
}

#[test]
fn goal_and_system_are_both_required() {
    for goal in [false, true] {
        for boundary in [false, true] {
            let mut j = at(FLOW, 4);
            ok(
                &mut j,
                e(
                    "v",
                    json!({"type":"inspect","task":"brief1","submission":"s1","evidence":"w","goal_ok":goal,"system_ok":boundary}),
                ),
            );
            let a = e(
                "a",
                json!({"type":"accept","task":"brief1","inspection":"v"}),
            );
            if goal && boundary {
                ok(&mut j, a)
            } else {
                no(&mut j, a, "needs current dual evidence")
            }
        }
    }
    let mut j = at(FLOW, 7);
    no(
        &mut j,
        e(
            "a",
            json!({"type":"accept","task":"brief1","inspection":"i1"}),
        ),
        "needs current dual evidence",
    );
    no(&mut j, permit("grant1"), "missing current acceptance");
    no(
        &mut j,
        e(
            "m",
            json!({"type":"propose","kind":"lesson","source":"s2","tags":["blue"],"until":55,"acceptance":"bogus"}),
        ),
        "missing task acceptance",
    );
    no(
        &mut j,
        e(
            "m",
            json!({"type":"propose","kind":"lesson","source":"s2","tags":["blue"],"until":55}),
        ),
        "lesson needs acceptance",
    );
}

#[test]
fn delivered_tasks_are_terminal() {
    let mut j = at(FLOW, 14);
    ok(&mut j, reserve("slot", "permit"));
    no(
        &mut j,
        reserve("again", "permit"),
        "already reserved or unavailable",
    );
    no(&mut j, permit("other"), "missing current acceptance");
    ok(
        &mut j,
        e(
            "rev",
            json!({"type":"revoke","task":"brief1","grant":"permit"}),
        ),
    );
    ok(&mut j, settle("receipt", true));
    no(&mut j, settle("again", true), "stale reservation");
    no(&mut j, permit("new"), "missing current acceptance");
    assert_eq!(j.view()["state"]["tasks"]["brief1"]["phase"], "delivered");
}

#[test]
fn no_replay_after_failure_or_withdrawal() {
    let mut j = at(FLOW, 14);
    ok(&mut j, reserve("slot", "permit"));
    ok(&mut j, settle("fail", false));
    no(&mut j, reserve("again", "permit"), "invalid authority");
    ok(&mut j, permit("fresh"));
    no(&mut j, reserve("late", "permit"), "invalid authority");
    no(
        &mut j,
        e(
            "wrong",
            json!({"type":"reserve","task":"brief1","grant":"fresh","effect":"send"}),
        ),
        "invalid authority",
    );
    let mut expired = reserve("expired", "fresh");
    expired.at = 42;
    no(&mut j, expired, "invalid authority");
    ok(&mut j, reserve("again", "fresh"));
    no(&mut j, settle("old-response", true), "stale reservation");
}

#[test]
fn dormancy_is_not_deletion_and_recall_is_not_permission() {
    let mut j = at(FLOW, 15);
    let tags = parse_tags("delivery").unwrap();
    assert_eq!(j.state().recall(16, &tags, false, 10).unwrap().len(), 1);
    let both = j.state().recall(16, &tags, true, 10).unwrap();
    assert!(both[1].lead_only);
    no(&mut j, reserve("new", "permit"), "invalid authority");
    assert_eq!(j.state().recall(100, &tags, true, 10).unwrap().len(), 1);
    assert!(j.state().recall(200, &tags, true, 10).unwrap().is_empty());
    assert!(j.state().recall(14, &tags, true, 10).is_err());
    ok(&mut j, e("del", json!({"type":"forget","memory":"idea"})));
    no(
        &mut j,
        e("res", json!({"type":"wake","memory":"idea"})),
        "not dormant or expired",
    );
    assert_eq!(j.state().recall(16, &tags, true, 10).unwrap().len(), 1);
}

#[test]
fn candidates_stay_hidden_and_corrections_require_a_peer() {
    let mut j = at(FLOW, 9);
    let tags = parse_tags("delivery").unwrap();
    assert!(j.state().recall(16, &tags, true, 6).unwrap().is_empty());
    ok(
        &mut j,
        e(
            "deny",
            json!({"type":"review","memory":"memo1","approve":false}),
        ),
    );
    no(
        &mut j,
        e(
            "change",
            json!({"type":"review","memory":"memo1","approve":true}),
        ),
        "not a current candidate",
    );
    let mut j = at(FLOW, 15);
    no(
        &mut j,
        e(
            "bad",
            json!({"type":"correct","memory":"memo1","replacement":"idea"}),
        ),
        "replacement must be an active peer",
    );
    ok(
        &mut j,
        e(
            "idea2",
            json!({"type":"propose","kind":"idea","source":"ink","tags":["delivery"],"until":20}),
        ),
    );
    ok(
        &mut j,
        e(
            "allow",
            json!({"type":"review","memory":"idea2","approve":true}),
        ),
    );
    ok(
        &mut j,
        e(
            "fix",
            json!({"type":"correct","memory":"idea","replacement":"idea2"}),
        ),
    );
    no(
        &mut j,
        e("old", json!({"type":"wake","memory":"idea"})),
        "not dormant or expired",
    );
    assert_eq!(j.state().recall(20, &tags, true, 6).unwrap().len(), 1);
}

#[test]
fn learning_is_scoped_reversible_and_does_not_see_labels_twice() {
    let mut j = at(POLICY, 1);
    no(
        &mut j,
        e("adopt", json!({"type":"adopt","trial":"fit1"})),
        "probe missing, failed or stale",
    );
    let mut probe: Event = serde_json::from_str(POLICY.lines().nth(1).unwrap()).unwrap();
    if let Action::Probe { labels, .. } = &mut probe.action {
        labels[0].sample = "a".parse().unwrap();
    }
    no(&mut j, probe, "sample reused");
    let mut j = at(POLICY, 5);
    no(
        &mut j,
        e("adopt", json!({"type":"adopt","trial":"fit2"})),
        "probe missing, failed or stale",
    );
    assert_eq!(j.view()["state"]["minimum_hits"], 2);
    let combined = format!(
        "{FLOW}{}",
        POLICY
            .lines()
            .take(3)
            .map(|l| {
                let mut e: Event = serde_json::from_str(l).unwrap();
                e.at += 15;
                serde_json::to_string(&e).unwrap() + "\n"
            })
            .collect::<String>()
    );
    let mut j = Journal::replay(combined.as_bytes()).unwrap();
    let tags = parse_tags("delivery").unwrap();
    assert!(j.state().recall(19, &tags, false, 6).unwrap().is_empty());
    assert_eq!(
        j.state()
            .recall(19, &parse_tags("delivery,evidence").unwrap(), false, 6)
            .unwrap()
            .len(),
        1
    );
    let mut back = e(
        "reset",
        json!({"type":"revert","trial":"fit1","reason":"new-scope"}),
    );
    back.at = 19;
    ok(&mut j, back);
    assert_eq!(j.state().recall(20, &tags, false, 6).unwrap().len(), 1);
}

#[test]
fn malformed_or_overbroad_inputs_are_rejected() {
    for row in [
        r#"{"id":"a","at":1,"role":"agent","action":{"type":"wake","memory":"x","read_all":true}}"#,
        r#"{"id":"bad path","at":1,"role":"agent","action":{"type":"wake","memory":"x"}}"#,
        r#"{"id":"a","id":"b","at":1,"role":"agent","action":{"type":"wake","memory":"x"}}"#,
    ] {
        assert!(serde_json::from_str::<Event>(row).is_err());
    }
    assert!(Journal::replay(FLOW.trim().as_bytes()).is_err());
    assert!(Journal::replay(vec![b'x'; 70_000].as_slice()).is_err());
}
