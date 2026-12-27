use shushu::{
    Event, Role,
    journal::{self, Journal},
};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
};

struct Dir(PathBuf);
static N: AtomicUsize = AtomicUsize::new(0);
impl Dir {
    fn fresh() -> Self {
        let p = std::env::temp_dir().join(format!(
            "shushu-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> PathBuf {
        self.0.join("session.journal")
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn script() -> Vec<Event> {
    include_str!("../samples/journey.jsonl")
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
#[test]
fn every_restart_matches_a_single_run_and_external_pin_catches_restore() {
    let d = Dir::fresh();
    let mut head = "root".to_string();
    let mut expected = Journal::default();
    let mut old = vec![];
    for (i, e) in script().into_iter().enumerate() {
        expected.step(e.role, &head, &e).unwrap();
        let j = journal::append(&d.path(), e.role, &head, &e).unwrap();
        assert_eq!(j.head(), expected.head());
        assert!(journal::load(&d.path(), Some(&head)).is_err());
        head = j.head().to_string();
        assert_eq!(
            journal::load(&d.path(), Some(&head)).unwrap().view(),
            expected.view()
        );
        if i == 13 {
            old = fs::read(d.path()).unwrap();
        }
    }
    fs::write(d.path(), old).unwrap();
    assert!(journal::load(&d.path(), None).is_ok());
    assert!(journal::load(&d.path(), Some(&head)).is_err());
    let retry: Event = serde_json::from_str(include_str!("../samples/denied.json")).unwrap();
    assert!(journal::append(&d.path(), Role::Agent, &head, &retry).is_err());
}
#[test]
fn concurrent_updates_have_one_winner() {
    let d = Dir::fresh();
    let gate = Arc::new(Barrier::new(6));
    let handles: Vec<_> = (0..6)
        .map(|_| {
            let p = d.path();
            let g = gate.clone();
            std::thread::spawn(move || {
                let first = &script()[0];
                g.wait();
                journal::append(&p, Role::Human, "root", first).is_ok()
            })
        })
        .collect();
    assert_eq!(
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .filter(|ok| *ok)
            .count(),
        1
    );
    assert_eq!(
        journal::load(&d.path(), None).unwrap().view()["state"]["events"],
        1
    );
}
#[test]
fn truncated_tail_is_never_silently_accepted() {
    let d = Dir::fresh();
    let steps = script();
    let j = journal::append(&d.path(), Role::Human, "root", &steps[0]).unwrap();
    let mut file = fs::OpenOptions::new().append(true).open(d.path()).unwrap();
    file.write_all(b"{").unwrap();
    let bytes = fs::read(d.path()).unwrap();
    assert!(journal::append(&d.path(), Role::Agent, j.head(), &steps[1]).is_err());
    assert_eq!(fs::read(d.path()).unwrap(), bytes);
}

#[cfg(unix)]
#[test]
fn refuse_links_and_loose_writer_permissions() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let d = Dir::fresh();
    let steps = script();
    let first = journal::append(&d.path(), Role::Human, "root", &steps[0]).unwrap();
    let link = d.0.join("alias");
    symlink(d.path(), &link).unwrap();
    assert!(journal::load(&link, None).is_err());
    fs::set_permissions(d.path(), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(journal::append(&d.path(), Role::Agent, first.head(), &steps[1]).is_err());
    fs::hard_link(d.path(), d.0.join("copy")).unwrap();
    assert!(journal::load(&d.path(), None).is_err());
}
#[test]
fn public_cli_has_no_implicit_action() {
    let out = Command::new(env!("CARGO_BIN_EXE_shushu"))
        .arg("demo")
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["outbound_actions"], 0);
    assert_eq!(v["rejected_attempt"], "invalid authority");
    let err = Command::new(env!("CARGO_BIN_EXE_shushu"))
        .arg("send")
        .output()
        .unwrap();
    assert_eq!(err.status.code(), Some(2));
    assert!(err.stdout.is_empty());
}

#[test]
fn a_thousand_handoffs_preserve_the_original_contract() {
    let mut log = String::new();
    let open = script()[0].clone();
    log += &serde_json::to_string(&open).unwrap();
    log.push('\n');
    for n in 1..=1_000 {
        let pause = serde_json::json!({"id":format!("p{n}"),"at":2*n,"role":"agent","action":{
            "type":"pause","task":"brief1","revision":"brief1","checkpoint":format!("snapshot{n}"),"next":"confirm-receipt"
        }});
        let resume = serde_json::json!({"id":format!("r{n}"),"at":2*n+1,"role":"agent","action":{
            "type":"resume","task":"brief1","pause":format!("p{n}")
        }});
        log += &format!("{pause}\n{resume}\n");
    }
    let j = Journal::replay(log.as_bytes()).unwrap();
    let state = j.view();
    assert_eq!(state["state"]["events"], 2001);
    assert_eq!(
        state["state"]["tasks"]["brief1"]["checkpoint"]["snapshot"],
        "snapshot1000"
    );
    assert_eq!(
        state["state"]["tasks"]["brief1"]["criterion"],
        "signed-count"
    );
    assert_eq!(state["state"]["tasks"]["brief1"]["phase"], "working");
}
