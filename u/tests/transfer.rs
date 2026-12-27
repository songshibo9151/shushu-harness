//! An independent specification of the training exercise. No re-use of U expressions.
use std::fs;
use std::process::Command;
use ulang::runtime::Cache;
use ulang::{compile, parse};
const SOURCE: &str = include_str!("../tour/交接.u");
const CLI: &str = env!("CARGO_BIN_EXE_ulang");

#[test]
fn transfer_entire_domain_and_mutation() {
    let program = parse(SOURCE).unwrap();
    let plan = compile(&program).unwrap();
    let audit = plan.audit(&[]).unwrap();
    assert_eq!(
        (audit.accepted, audit.stopped, audit.failed),
        (264, 1464, 0)
    );
    assert!(audit.counterexample.is_none());
    assert!(plan.explain().contains("可忽略 版本号"));
    let variant = SOURCE.replace("齐备 && 现场 == \"签收\"", "齐备");
    let bad_program = parse(&variant).unwrap();
    let bad = compile(&bad_program).unwrap().audit(&[]).unwrap();
    assert_eq!((bad.accepted, bad.stopped, bad.failed), (232, 1464, 32));
    assert!(
        bad.counterexample
            .unwrap()
            .contains("例 真, 假, \"待核\", 1, 1, 1")
    );
}

#[test]
fn transfer_reference_on_interpreter_and_native() {
    let program = parse(SOURCE).unwrap();
    let plan = compile(&program).unwrap();
    let mut ctx = Cache::new(&[], &program.spec.texts);
    let mut data = String::from("可查\t已撤销\t现场\t约定数\t实收数\t版本号\n");
    let mut expected = vec![];
    for i in 0..1728 {
        // Coprime stride permutes all rows, so the binding order cannot hide stale fields.
        let code = i * 101 % 1728;
        let ticket = 1 + code % 2;
        let got = code / 2 % 9;
        let goal = 1 + code / 18 % 8;
        let state = code / 144 % 3;
        let withdraw = code / 432 % 2;
        let can_see = code / 864;
        let word = ["待核", "签收", "退回"][state as usize];
        let row = [can_see, withdraw, state, goal, got, ticket];
        let frame = plan.step(&mut ctx, &row).unwrap();
        data.push_str(&format!(
            "{can_see}\t{withdraw}\t{word}\t{goal}\t{got}\t{ticket}\n"
        ));
        let denied = match (can_see, withdraw, got > goal) {
            (0, _, _) => Some((-1, "无查阅权")),
            (_, 1, _) => Some((-2, "已撤销")),
            (_, _, true) => Some((-3, "超额需复核")),
            _ => None,
        };
        let result = if let Some((status, reason)) = denied {
            assert_eq!(frame.status, status);
            assert!(frame.values.is_empty());
            format!("\"状态\":\"止\",\"原因\":\"{reason}\"}}")
        } else {
            let done = state == 1 && goal == got;
            let missing = goal - got;
            assert_eq!(frame.status, 0);
            assert_eq!(frame.values, [i64::from(done), missing, ticket, state]);
            format!(
                "\"状态\":\"兑现\",\"行\":{{\"完成\":{done},\"差额\":{missing}}},\"据\":{{\"回执号\":{ticket},\"现场状态\":\"{word}\"}}}}"
            )
        };
        expected.push(result);
    }
    let dir = std::env::temp_dir().join(format!("ulang-transfer-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let tsv = dir.join("普通输入.tsv");
    fs::write(&tsv, data).unwrap();
    let to = dir.join("交接");
    let build = Command::new(CLI)
        .args(["build", "tour/交接.u", "-o"])
        .arg(&to)
        .output()
        .unwrap();
    assert!(build.status.success(), "{:?}", build);
    let native = Command::new(&to).arg("--input").arg(&tsv).output().unwrap();
    let checked = Command::new(CLI)
        .args(["verify", "tour/交接.u", "--input"])
        .arg(&tsv)
        .output()
        .unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(native.status.success() && checked.status.success());
    assert_eq!(native.stdout, checked.stdout);
    let text = String::from_utf8(native.stdout).unwrap();
    assert_eq!(text.lines().count(), expected.len());
    for (i, (line, want)) in text.lines().zip(expected).enumerate() {
        assert!(
            line.ends_with(&format!("\"序\":{},{}", i + 1, want)),
            "{line} {want}"
        );
    }
}
