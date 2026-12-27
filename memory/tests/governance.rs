use serde_json::{Value, json};
use shushu_memory::dispatch::{pick, route};
#[test]
fn plans_only_subsets() {
    let domains = [
        "whole_brain",
        "soul_safety",
        "workbuddy_bridge",
        "project_archive",
    ];
    let mut input = json!({"agent":{"read_domains":domains,"write_domains":["whole_brain"],"memory_role":"consumer","enabled":true,"owner_context":true},"owner":true,"requested":[],"query":"之前的音乐视频如何复用？"});
    assert_eq!(
        route(&input).unwrap()["allowed"].as_array().unwrap().len(),
        4
    );
    input["task"] = true.into();
    assert_eq!(
        route(&input).unwrap()["allowed"],
        json!(["workbuddy_bridge"])
    );
    input["requested"] = json!(["whole_brain", "people_graph"]);
    assert_eq!(route(&input).unwrap()["allowed"], json!([]));
    input["requested"] = json!([]);
    input["query"] = "不要查以前的记忆".into();
    assert_eq!(route(&input).unwrap()["allowed"], json!(["soul_safety"]));
    input["agent"]["owner_context"] = false.into();
    assert!(route(&input).is_err());
    input["write"] = true.into();
    input["domain"] = "community".into();
    assert!(route(&input).is_err());
    input["domain"] = "whole_brain".into();
    assert_eq!(route(&input).unwrap()["status"], "needs_review");
    for flag in [false.into(), json!("true"), Value::Null] {
        input["agent"]["enabled"] = flag;
        assert!(route(&input).is_err());
    }
}
fn item(id: &str, score: i64) -> Value {
    json!({"domain":"whole_brain","memory_id":format!("whole_brain:{id}"),"review_needed":false,
          "record":{"title":"音乐视频练习","summary":"分段讲解制作经验","brain_id":id,
          "governance":{"status":"approved"},"confidence":"high","updated_at":"2020-01-01",
          "source_refs":[{"ref":"fictional"}],
          "retrieval_signal":{"private_rank":true,"score":score,"mode":"rust_native","matched_intent":true}}})
}
#[test]
fn equal_title_does_not_identify_a_single_fact() {
    let mut first = item("a", 79);
    let mut second = item("b", 37);
    let query = "以前的音乐视频怎么制作？";
    first["record"]["title"] = query.into();
    second["record"]["title"] = query.into();
    assert!(
        pick(&json!({"query":query,"rows":[first,second]}))
            .unwrap()
            .is_null()
    );
}
#[test]
fn never_substitute_a_disputed_lead() {
    let pick_pair = |a: Value, b: Value| {
        pick(&json!({"query":"以前的音乐视频怎么制作？","rows":[a,b]})).unwrap()
    };
    let mut best = item("a", 55);
    assert_eq!(pick_pair(best.clone(), item("b", 40)), 0);
    assert!(pick_pair(best.clone(), item("b", 54)).is_null());
    best["review_needed"] = true.into();
    assert!(pick_pair(item("b", 40), best).is_null());
    let mut invalid = item("a", 51);
    invalid["record"]["source_refs"] = json!([{"ref":" "}]);
    assert!(pick_pair(invalid, item("b", 40)).is_null());
    for key in [
        "revoked",
        "deleted",
        "review_needed",
        "provisional",
        "retracted",
    ] {
        let mut invalid = item("a", 50);
        invalid["record"][key] = true.into();
        assert!(pick_pair(invalid, item("b", 40)).is_null());
    }
}
#[test]
fn revoked_future_and_expired_cannot_speak() {
    for (key, val) in [
        ("valid_from", "2999-01-01"),
        ("expires_at", "2020-01-01"),
        ("review_after", "2020-01-01"),
        ("review_after", "invalid"),
    ] {
        let mut row = item("fixture", 50);
        row["record"]["governance"][key] = val.into();
        assert!(
            pick(&json!({"query":"以前的音乐视频怎么制作？","rows":[row]}))
                .unwrap()
                .is_null()
        );
    }
}
