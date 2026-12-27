use shushu_memory::{Edge, Index, Row, Scope, tier};
fn row(name: &str, privacy: &str) -> serde_json::Value {
    serde_json::json!({"candidate_id":name,"status":"approved","privacy":privacy,"room_id":"a","kind":"method","confidence":"high","title":"晨光乐谱","tags":[],"summary":"测试内容","valid_from_us":0,"expires_us":100,"review_us":100})
}
fn rows(v: Vec<serde_json::Value>) -> Vec<Row> {
    v.into_iter()
        .map(|r| serde_json::from_value(r).unwrap())
        .collect()
}
fn edge(a: &str, b: &str, r: &str) -> Edge {
    Edge {
        from: a.to_owned(),
        to: b.to_owned(),
        relation: r.to_owned(),
    }
}
#[test]
fn prevent_leaks_and_cross_scope_stats() {
    let base = row("visible", "group_shared");
    let private = row("secret", "owner_private");
    let mut wrong = row("wrong", "group_shared");
    wrong["room_id"] = "b".into();
    let scope = || Scope::Room("a".into());
    let got = Index::build(
        rows(vec![base.clone(), private, wrong]),
        scope(),
        1,
        vec![
            edge("visible", "wrong", "supports"),
            edge("secret", "visible", "contradicts"),
        ],
    )
    .unwrap()
    .query("乐谱", 6);
    let expected = Index::build(rows(vec![base]), scope(), 1, vec![])
        .unwrap()
        .query("乐谱", 6);
    assert_eq!(got.len(), 1);
    assert_eq!(
        serde_json::to_value(got).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}
#[test]
fn scoped_graph() {
    let got = Index::build(
        rows(vec![row("a", "public"), row("b", "public")]),
        Scope::Public,
        1,
        vec![edge("a", "b", "supports"), edge("b", "a", "supersedes")],
    )
    .unwrap()
    .query("乐谱", 6);
    assert_eq!(got[1].related, ["a"]);
    assert!(got.iter().all(|x| x.review_needed));
}
#[test]
fn reject_stale_and_unverified() {
    for (k, v) in [
        ("expires_us", 1.into()),
        ("review_us", 1.into()),
        ("valid_from_us", 2.into()),
        ("status", "needs_review".into()),
        ("status", "revoked".into()),
        ("privacy", "unknown".into()),
    ] {
        let mut r = row("a", "public");
        r[k] = v;
        assert!(
            Index::build(rows(vec![r]), Scope::Owner, 1, vec![])
                .unwrap()
                .query("晨光", 6)
                .is_empty()
        );
    }
}
#[test]
fn exclude_control_packets_not_user_mentions() {
    let mut r = row("a", "owner_private");
    r["summary"] = "世博，<heartbeat <decisionDONTNOTIFY".into();
    let mut t = r.clone();
    t["candidate_id"] = "b".into();
    t["tags"] = serde_json::json!(["task_completion_report"]);
    let i = Index::build(rows(vec![r, t]), Scope::Owner, 1, vec![]).unwrap();
    assert_eq!(i.query("晨光", 6).len(), 1);
    assert!(i.query("怎么知道", 6).is_empty());
    assert!(i.query("寒江", 6).is_empty());
}
#[test]
fn duplicate_revision() {
    assert!(
        Index::build(
            rows(vec![row("a", "public"), row("a", "public")]),
            Scope::Public,
            1,
            vec![]
        )
        .is_err()
    );
}
#[test]
fn boundary_and_priorities() {
    let mut r = row("test", "public");
    r["title"] = "fragment".into();
    assert!(
        Index::build(rows(vec![r]), Scope::Owner, 1, vec![])
            .unwrap()
            .query("RAG", 6)
            .is_empty()
    );
    assert_eq!(
        tier("community", "held", "original_text_expired", true),
        "frozen_unverifiable"
    );
    assert_eq!(
        tier("correction", "held", "original_text_expired", false),
        "hot_active"
    );
}
