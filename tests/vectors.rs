//! Public positive and negative vectors, shared with independent readers.
use serde::Deserialize;
use shushu::{Event, Role, journal::Journal};

#[derive(Deserialize)]
struct Vectors {
    protocol: String,
    initial: String,
    streams: Vec<Stream>,
}
#[derive(Deserialize)]
struct Stream {
    path: String,
    heads: Vec<String>,
    refusals: Vec<Refusal>,
}
#[derive(Deserialize)]
struct Refusal {
    prefix: usize,
    via: Role,
    event: Event,
    error: String,
}

#[test]
fn every_wire_checkpoint_and_rejected_transition() {
    let vectors: Vectors = serde_json::from_str(include_str!("../protocol/vectors.json")).unwrap();
    assert_eq!(vectors.protocol, "shushu/v1");
    assert_eq!(vectors.initial, Journal::default().head());
    let mut checked = (0, 0);
    for stream in vectors.streams {
        let trace = match stream.path.as_str() {
            "samples/journey.jsonl" => include_str!("../samples/journey.jsonl"),
            "samples/amendments.jsonl" => include_str!("../samples/amendments.jsonl"),
            "samples/policy.jsonl" => include_str!("../samples/policy.jsonl"),
            _ => panic!("unknown test fixture"),
        };
        let rows: Vec<Event> = trace
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(rows.len(), stream.heads.len());
        let mut journal = Journal::default();
        for n in 0..=rows.len() {
            let previous = journal.head().to_owned();
            let prior = journal.view();
            for bad in stream.refusals.iter().filter(|r| r.prefix == n) {
                assert_eq!(
                    journal.step(bad.via, &previous, &bad.event),
                    Err(bad.error.as_str()),
                    "{} after {n} events",
                    stream.path
                );
                assert_eq!(journal.view(), prior);
                checked.1 += 1;
            }
            if let Some(event) = rows.get(n) {
                journal.step(event.role, &previous, event).unwrap();
                journal.check_head(&stream.heads[n]).unwrap();
                checked.0 += 1;
            }
        }
        assert!(stream.refusals.iter().all(|r| r.prefix <= rows.len()));
        assert_eq!(
            journal.view(),
            Journal::replay(trace.as_bytes()).unwrap().view()
        );
    }
    assert_eq!(checked, (41, 19));
}

#[test]
fn agent_catalog_points_to_local_files() {
    use std::path::{Component, Path};
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../agent-manifest.json")).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(manifest["license"], env!("CARGO_PKG_LICENSE"));
    assert_eq!(manifest["repository"], env!("CARGO_PKG_REPOSITORY"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dirs = manifest["entrypoints"].as_object().unwrap().values();
    let links = manifest["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|x| x["paths"].as_array().unwrap());
    for item in dirs.chain(links) {
        let file = Path::new(item.as_str().unwrap());
        assert!(
            file.components()
                .all(|part| matches!(part, Component::Normal(_)))
        );
        assert!(root.join(file).is_file(), "{}", file.display());
    }
    for line in include_str!("../llms.txt").lines() {
        if let Some((_, file)) =
            line.split_once("https://raw.githubusercontent.com/songshibo9151/shushu-harness/main/")
        {
            assert!(
                root.join(file.strip_suffix(')').unwrap()).is_file(),
                "{line}"
            );
        }
    }
}
