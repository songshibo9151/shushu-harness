//! Counts and one aggregate digest only, never memory contents.
use shushu_memory::{contract::*, store::Store};
fn main() -> Result<()> {
    let root = std::env::args_os().nth(1).ok_or("root")?;
    let db = Store::read_only(std::path::Path::new(&root))?;
    let rows = db.effective()?;
    println!(
        "{} {} {}",
        rows.len(),
        rows.iter().filter(|r| r["status"] == "approved").count(),
        hash(canonical(&serde_json::Value::Array(rows)))
    );
    Ok(())
}
