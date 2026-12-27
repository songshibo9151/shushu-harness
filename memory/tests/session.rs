//! These are process-local fixtures, never identity attestations.
use serde_json::json;
use shushu_memory::{
    session::{Host, preflight, reviewed},
    store::Store,
};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Tree(PathBuf);
impl Drop for Tree {
    fn drop(&mut self) {
        // Remove only the unique directory created by this test.
        fs::remove_dir_all(&self.0).expect("remove fixture");
    }
}
static NEXT: AtomicUsize = AtomicUsize::new(0);
const Q: &str = "那次短视频平台的多图为什么没打算配音频？";
const REG: &str = "durable_state/memory_center/agent_registry.json";
fn setup() -> (Tree, Store) {
    let dir = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "shushu-rust-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let root = Tree(dir);
    for name in [
        "durable_state/whole_brain",
        "durable_state/memory_center",
        "state",
    ] {
        fs::create_dir_all(root.0.join(name)).unwrap();
    }
    for name in [
        "durable_state/whole_brain/candidates",
        "durable_state/whole_brain/transitions",
        "durable_state/memory_center/neural_edges",
        "durable_state/memory_center/usage_feedback",
        "state/events",
    ] {
        fs::write(root.0.join(format!("{name}.jsonl")), []).unwrap();
    }
    let mut roles = json!({});
    for role in ["workbuddy-agent", "voice_context_broker", "brain_provider"] {
        roles[role] = json!({"read_domains":["whole_brain"],"enabled":true,"owner_context":true,
             "gateway_consumer":true,"memory_role":"consumer"});
    }
    fs::write(root.0.join(REG), json!({"agents":roles}).to_string()).unwrap();
    fs::write(
        root.0
            .join("durable_state/memory_center/domain_registry.json"),
        json!({"domains":{"whole_brain":{"authority_rank":10}}}).to_string(),
    )
    .unwrap();
    let db = Store::sandbox(&root.0).unwrap();
    let p = db
        .propose(
            &json!({"kind":"event","title":"短视频平台的多图不配音频",
        "summary":"这次只发图片和文案，暂时不配音频。","source_refs":["mock"],"confidence":"high"}),
            "curator",
            "2026-01-01",
        )
        .unwrap();
    db.review(
        &json!({"candidate_id":p["candidate"]["candidate_id"],"action":"approve","reason":"mock"}),
        "owner_check",
        "2026-01-02",
    )
    .unwrap();
    let readonly = Store::read_only(&root.0).unwrap();
    (root, readonly)
}
#[test]
fn every_stage_is_revocable() {
    let (_root, db) = setup();
    for h in [Host::WeChatDirect, Host::LocalVoice, Host::WorkBuddy] {
        preflight(&db, h).unwrap();
        let mut count = 0;
        assert!(
            reviewed(&db, h, Q, || {
                count += 1;
                true
            })
            .unwrap()
            .is_some()
        );
        assert_eq!(count, 7);
        for cut in 1..=count {
            let mut n = 0;
            assert!(
                reviewed(&db, h, Q, || {
                    n += 1;
                    n != cut
                })
                .is_err()
            );
            assert_eq!(n, cut);
        }
        assert!(
            reviewed(&db, h, "不要查之前的短视频", || true)
                .unwrap()
                .is_none()
        );
    }
}
#[test]
fn changed_registry_invalidates_pending_result() {
    let (root, db) = setup();
    let mut n = 0;
    let result = reviewed(&db, Host::WorkBuddy, Q, || {
        n += 1;
        if n == 7 {
            fs::write(root.0.join(REG), b"{}").unwrap()
        }
        true
    });
    assert_eq!(result.unwrap_err(), "source changed");
    assert!(preflight(&db, Host::WorkBuddy).is_err());
}
