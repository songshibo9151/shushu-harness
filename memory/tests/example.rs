use std::io::Write;
use std::process::{Command, Stdio};
#[test]
fn public_example_only_returns_eligible_ids() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_recall"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(include_bytes!("../../samples/room.json"))
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["results"].as_array().unwrap().len(), 2);
    for q in v["results"].as_array().unwrap() {
        let mut ids = q
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        ids.sort();
        assert_eq!(ids, ["public-note", "room-note"]);
    }
}
