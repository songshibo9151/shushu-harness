//! Read a projection of domain/action/reason only. No review or write authority.
use serde::Deserialize;
use std::io::{self, Read};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    domain: String,
    action: String,
    reason: String,
    #[serde(default)]
    new: bool,
}
fn main() -> Result<(), &'static str> {
    let mut data = Vec::new();
    io::stdin()
        .take(4_194_305)
        .read_to_end(&mut data)
        .map_err(|_| "stdin")?;
    if data.len() > 4_194_304 {
        return Err("oversized");
    }
    let items: Vec<Item> = serde_json::from_slice(&data).map_err(|_| "schema")?;
    let tiers: Vec<_> = items
        .iter()
        .map(|i| shushu_memory::tier(&i.domain, &i.action, &i.reason, i.new))
        .collect();
    println!("{}", serde_json::json!(tiers));
    Ok(())
}
