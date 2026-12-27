//! Single request, single authorization scope, one snapshot. No daemon, no cache between requests.
use serde::Deserialize;
use shushu_memory::{Edge, Index, Row, Scope};
use std::io::{self, Read};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    scope: Scope,
    rows: Vec<Row>,
    queries: Vec<String>,
    #[serde(default)]
    edges: Vec<Edge>,
}
fn main() -> Result<(), &'static str> {
    let mut raw = Vec::new();
    let max = 32 * 1024 * 1024;
    io::stdin()
        .take(max + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "stdin")?;
    if raw.len() > max as usize {
        return Err("large request");
    }
    let b: Batch = serde_json::from_slice(&raw).map_err(|_| "request schema")?;
    if b.queries.len() > 240
        || b.rows.len() > 10000
        || b.edges.len() > 100000
        || b.queries.iter().any(|q| q.chars().count() > 800)
    {
        return Err("batch size");
    }
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_micros() as i64)
            .unwrap_or(i64::MAX)
    };
    let at = now();
    let deadline = b
        .rows
        .iter()
        .flat_map(|r| r.deadlines())
        .filter(|t| *t > at)
        .min()
        .unwrap_or(i64::MAX);
    let start = Instant::now();
    let idx = Index::build(b.rows, b.scope, at, b.edges)?;
    let build_us = start.elapsed().as_micros();
    let mut timings = vec![];
    let mut results = vec![];
    for q in b.queries {
        let clock = Instant::now();
        let hits = idx.query(&q, 6);
        timings.push(clock.elapsed().as_micros());
        results.push(hits);
    }
    if now() >= deadline {
        return Err("stale snapshot");
    }
    println!(
        "{}",
        serde_json::json!({"results":results,"build_us":build_us,"timings_us":timings})
    );
    Ok(())
}
