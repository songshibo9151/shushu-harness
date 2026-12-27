//! Run one U session inside an existing Rust process. No subprocess or file writes.
//! For a new principal, a new input snapshot or different source, make a new Cache.
#![forbid(unsafe_code)]
use ulang::{
    compile, parse,
    runtime::{self, Cache, Opt},
};

const SOURCE: &str = include_str!("全港调拨.u");

fn show() -> Result<Vec<String>, String> {
    let p = parse(SOURCE)?;
    let engine = compile(&p)?;
    let mut current = Cache::new(&[], &p.spec.texts);
    current.bind(&p.spec, &Opt::default())?;
    let mut receipts = Vec::new();
    // The host supplies only the fields in source order. U owns every rule.
    // The third event proposes a change outside the stated budget.
    let rows = [
        [1, 0, 0, 1, 0, 5, 100, 1],
        [1, 0, 1, 2, 7, 5, 100, 2],
        [1, 0, 1, 1, 0, 5, 1, 3],
        [1, 1, 1, 3, 0, 5, 100, 4],
        [1, 0, 0, 1, 0, 5, 100, 5],
    ];
    for (index, row) in rows.iter().enumerate() {
        let frame = engine.step(&mut current, row)?;
        receipts.push(runtime::render(&p.spec, &current, &frame, index + 1)?);
    }
    Ok(receipts)
}

fn main() -> Result<(), String> {
    for receipt in show()? {
        println!("{receipt}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_local_host_preserves_facts_and_keeps_program_sessions_separate() {
        let rows = show().unwrap();
        assert!(rows[0].contains("\"总库存\":27"));
        assert!(rows[1].contains("\"总库存\":32"));
        assert!(rows[2].contains("\"状态\":\"未通过\"") && !rows[2].contains("\"据\""));
        assert!(rows[3].contains("\"状态\":\"止\"") && !rows[3].contains("\"行\""));
        assert!(rows[4].contains("\"总库存\":32") && rows[4].contains("\"确认号\":5"));
        assert_eq!(show().unwrap(), rows);
    }
}
