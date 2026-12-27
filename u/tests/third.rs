use ulang::{
    compile, compile_plain, parse,
    runtime::{Cache, Policy, Store},
    shared::Session,
};
const TEAM: &str = include_str!("../examples/四岗合算.u");
const PORT: &str = include_str!("../examples/全港调拨.u");
const SUPPLY: &str = include_str!("../examples/保障判断.u");
const REVIEW: &str = include_str!("../examples/独立复点.u");
const COUNT: &str = include_str!("../examples/划线清点.u");

#[test]
fn independent_sources_share_committed_knowledge_in_only_one_session() {
    let p = [parse(PORT).unwrap(), parse(REVIEW).unwrap()];
    let mut session = Session::open(&p, None, Policy::Auto, true).unwrap();
    let mut other = Session::open(&p, None, Policy::Auto, true).unwrap();
    session
        .step("全港调拨", &[1, 0, 1, 2, 7, 5, 100, 1])
        .unwrap();
    assert_eq!(
        session.step("独立复点", &[1, 5]).unwrap().values,
        [12, 0, 32]
    );
    assert_eq!(session.counts().hits, 1);
    assert_eq!(other.step("独立复点", &[1, 5]).unwrap().values, [10, 1, 27]);
    assert_eq!(other.counts().hits, 0);
    assert_eq!(session.step("独立复点", &[0, 5]).unwrap().status, -1);
    assert_eq!(
        session
            .step("全港调拨", &[1, 0, 0, 2, 7, 5, 100, 2])
            .unwrap()
            .values,
        [20, 4, 32, 2]
    );
    assert_eq!(session.counts().scans, 2);
    assert!(session.step("越界", &[]).is_err());
    session.step("独立复点", &[1, 5]).unwrap();
    assert_eq!(session.counts().scans, 3);
    session.step("全港调拨", &[1, 0, 1, 1, 0, 5, 1, 3]).unwrap();
    assert_eq!(
        session.step("独立复点", &[1, 5]).unwrap().values,
        [12, 0, 32]
    );
    assert_eq!(session.counts().writes, 1);
}
#[test]
fn mismatched_sources_cannot_join() {
    for other in [
        PORT.to_string(),
        REVIEW.replace("4095", "4094"),
        REVIEW.replace("8, 2", "8, 1"),
        REVIEW.replace("库存", "仓储"),
    ] {
        let p = [parse(PORT).unwrap(), parse(&other).unwrap()];
        assert!(Session::open(&p, None, Policy::Auto, true).is_err());
    }
}
#[test]
fn joint_contract_is_atomic_on_late_failure() {
    let bad = TEAM.replace("验 多发量 == 达标仓", "验 批次 != 2 && 多发量 == 达标仓");
    let program = parse(&bad).unwrap();
    assert_eq!(
        program.task_names().collect::<Vec<_>>(),
        ["调拨", "留仓", "盘点", "扩容"]
    );
    let e = compile(&program).unwrap();
    let mut c = Cache::new(&[], &[]);
    let receipt = e.step(&mut c, &[1, 0, 1, 2, 7, 5, 100, 2]).unwrap();
    assert_eq!(receipt.status, 5);
    assert!(receipt.values.is_empty());
    assert_eq!(c.pool.as_ref().unwrap().values(), [8, 2, 5, 12]);
    assert_eq!(
        e.step(&mut c, &[1, 0, 0, 2, 7, 5, 100, 3]).unwrap().values,
        [17, 3, 10, 1, 4, 27, 3, 3]
    );
}
#[test]
fn ill_formed_tasks_and_unbounded_shifts_are_refused() {
    for (from, to) in [
        ("任务 留仓", "任务 调拨"),
        ("任务 留仓", "任务 留仓\n任务 额外"),
        ("验 早班仓数 == 项数(库存) 否则 \"漏仓\"", ""),
        ("行 早班仓数", "知 早班仓数"),
        ("每仓上限 - 1", "每仓上限 - 2"),
        ("每仓上限 - 1", "每仓上限 + 65535"),
        ("每仓上限 - 1", "每仓上限 + 新库存"),
        ("守 获准", "任务 早到\n守 获准"),
    ] {
        let src = if TEAM.contains(from) { TEAM } else { COUNT };
        assert!(src.contains(from));
        assert!(parse(&src.replace(from, to)).is_err(), "{from} -> {to}");
    }
}
#[test]
fn no_elements_are_read_for_a_partition_identity() {
    let program = parse(COUNT).unwrap();
    let optimized = compile(&program).unwrap();
    let old = compile_plain(&program).unwrap();
    let mut a = Cache::new(&[], &[]);
    let mut b = Cache::new(&[], &[]);
    for row in &program.spec.examples {
        assert_eq!(optimized.step(&mut a, row), old.step(&mut b, row));
    }
    assert_eq!(a.pool.as_ref().unwrap().counts.visits, 0);
    assert!(b.pool.as_ref().unwrap().counts.visits > 0);
    let edited = parse(&COUNT.replace("未到线 + 已到线", "未到线 + 已到线 + 1")).unwrap();
    assert_eq!(
        compile(&edited)
            .unwrap()
            .step(&mut a, &[1, 2])
            .unwrap()
            .status,
        1
    );
}
#[test]
fn exact_affine_rules_are_checked_over_all_small_states() {
    let code = r#"一体 有界等价
发心 "检查原式和编译后的同一性"
集合 数: 0..3
初值 0, 1
输入 改动: 布尔
输入 下标: 1..2
输入 值: 0..3
输入 线: 0..3
变更 数[下标] = 值 当 改动
任务 判界
行 额外 = 3 * 求和(最小(数, 线 + 1)) - 3 * 求和(最小(数, 线))
验 额外 == 计数(数 >= 线 + 1) * 3 否则 "边际错误"
任务 总额
行 实际 = 求和(最小(数, 线)) * 4 + 求和(超出(数, 线)) * 4
验 实际 == 求和(数) * 4 否则 "截断有误"
止"#;
    let program = parse(code).unwrap();
    let e = compile(&program).unwrap();
    assert_eq!(e.exhaustive(&[]).unwrap(), (1024, 0, 0));
    assert!(e.explain().contains("相邻限额"));
    let bad = parse(&code.replace("3 * 求和(最小(数, 线))", "2 * 求和(最小(数, 线))")).unwrap();
    let bad = compile(&bad).unwrap();
    assert!(!bad.explain().contains("相邻限额"));
    assert!(bad.audit(&[]).unwrap().failed > 0);
}
#[test]
fn shortcuts_cannot_change_trap_or_failure_priority() {
    for addition in [
        "知 风险 = 1 / (每仓上限 - 5)",
        "知 风险 = (9223372036854775807 + 求和(库存)) - 求和(库存)",
    ] {
        let program = parse(&PORT.replace("知 可调", &format!("{addition}\n知 可调"))).unwrap();
        let e = compile(&program).unwrap();
        assert!(!e.explain().contains("短判"));
        let mut c = Cache::new(&[], &[]);
        assert!(e.step(&mut c, &[1, 0, 1, 2, 22, 5, 1, 1]).is_err());
        assert_eq!(c.pool.as_ref().unwrap().values(), [8, 2, 5, 12]);
        assert_eq!(
            e.step(&mut c, &[0, 0, 1, 99, 22, 5, 1, 1]).unwrap().status,
            -1
        );
    }
    let p = parse(&PORT.replace("验 可发量 >=", "验 批次 != 1 && 可发量 >=")).unwrap();
    let e = compile(&p).unwrap();
    assert!(!e.explain().contains("短判"));
    let mut c = Cache::new(&[], &[]);
    assert_eq!(
        e.step(&mut c, &[1, 0, 1, 2, 22, 5, 1, 1]).unwrap().status,
        1
    );
    assert!(
        e.step(&mut c, &[1, 0, 1, 5, 22, 5, 1, 2])
            .unwrap_err()
            .contains("下标")
    );
}
#[test]
fn prefix_lower_bound_replaces_not_adds_the_pending_position() {
    let p = parse(PORT).unwrap();
    let e = compile(&p).unwrap();
    let mut c = Cache::new(&[], &[]);
    let accepted = e.step(&mut c, &[1, 0, 1, 1, 0, 10, 17, 1]).unwrap();
    assert_eq!(accepted.values, [17, 1, 19, 1]);
    let failed = e.step(&mut c, &[1, 0, 1, 4, 9, 10, 8, 2]).unwrap();
    assert_eq!(failed.status, 2);
    assert_eq!(c.pool.as_ref().unwrap().counts.early, 1);
    assert_eq!(c.pool.as_ref().unwrap().values(), [0, 2, 5, 12]);
}
#[test]
fn arbitrary_updates_match_unoptimized_interpreter_including_drift() {
    let n = 1024;
    let seed = (0..n).map(|i| (i * 3841 % 4096) as u16).collect::<Vec<_>>();
    for src in [PORT, TEAM, SUPPLY] {
        let p = parse(src).unwrap();
        let e = compile(&p).unwrap();
        let create = |plan, frequency| {
            let mut c = Cache::new(&[], &p.spec.texts);
            c.pool = Some(Box::new(
                Store::new(seed.clone(), 4095, true, plan, frequency).unwrap(),
            ));
            c
        };
        let mut contexts = Policy::TRIALS
            .into_iter()
            .flat_map(|v| [create(v, 0), create(v, 11)])
            .collect::<Vec<_>>();
        let mut oracle = create(Policy::Reference, 0);
        for i in 1..=1200 {
            let k = match i % 300 {
                0..=80 => 1 + (i % 2) * 16,
                81..=170 => 1 + (i % 4) * 440,
                171..=190 => 1 + 149 * i % 4096,
                _ => 1000,
            };
            let b = match i % 7 {
                0 => 0,
                1 => 23,
                2 => 50_000,
                3 => 781_000,
                4 => 4_000_000_000,
                _ => 1_000_000,
            };
            let x = [
                i64::from(i % 163 != 0),
                i64::from(i % 131 == 0),
                i64::from(i % 5 != 0),
                1 + (i * 187) % n,
                997 * i % 4096,
                k,
                b,
                i,
            ];
            let expected = e.direct(&mut oracle, &x).unwrap();
            for c in &mut contexts {
                assert_eq!(e.step(c, &x).unwrap(), expected, "{} {i}", p.spec.name);
                assert_eq!(
                    c.pool.as_ref().unwrap().values(),
                    oracle.pool.as_ref().unwrap().values()
                );
                assert_eq!(c.pool.as_ref().unwrap().counts.fallbacks, 0);
            }
        }
    }
}
#[test]
fn previously_full_answer_is_corrected_on_witness_commit() {
    let p = parse(SUPPLY).unwrap();
    let e = compile(&p).unwrap();
    let mut c = Cache::new(&[], &[]);
    let mut data = vec![100; 32];
    c.pool = Some(Box::new(
        Store::new(data.clone(), 4095, true, Policy::Auto, 0).unwrap(),
    ));
    for x in [
        [1, 0, 0, 1, 0, 100, 3200, 1],
        [1, 0, 1, 5, 0, 100, 20, 2],
        [1, 0, 0, 1, 0, 100, 3200, 3],
    ] {
        if x[2] != 0 {
            data[x[3] as usize - 1] = x[4] as u16;
        }
        let got = e.step(&mut c, &x).unwrap();
        assert_eq!(
            got.values[0],
            i64::from(data.iter().map(|v| *v as i64).sum::<i64>() >= x[6])
        )
    }
    assert_eq!(c.pool.as_ref().unwrap().counts.decisions, 1);
}
#[test]
fn stable_selection_ties_and_failed_trials() {
    use ulang::race::select;
    assert_eq!(
        select(|p| Ok(if p == Policy::Tree { 96 } else { 100 }))
            .unwrap()
            .chosen,
        Policy::Auto
    );
    assert_eq!(
        select(|p| Ok(if p == Policy::Bank { 60 } else { 100 }))
            .unwrap()
            .chosen,
        Policy::Bank
    );
    assert!(select(|_| Err("模拟失败".into())).is_err());
}
#[test]
fn discover_across_all_eight_offset_slots_without_example_values() {
    for steps in 2..=7 {
        let mut formula = format!("求和(最小(仓, 线)) - 求和(最小(仓, 线 - {steps}))");
        for i in 1..steps {
            formula.push_str(&format!(" - 计数(仓 >= 线 - {i})"))
        }
        let code = format!(
            "一体 联审\n发心 \"等价消元\"\n集合 仓: 0..7\n初值 1,2\n输入 改动: 布尔\n输入 仓号: 1..2\n输入 新值: 0..1\n输入 线: {steps}..8\n变更 仓[仓号] = 新值 当 改动\n行 边际 = {formula}\n验 边际 == 计数(仓 >= 线) 否则 \"错误\"\n止"
        );
        let p = parse(&code).unwrap();
        let e = compile(&p).unwrap();
        assert!(e.explain().contains("差分系数相消"));
        assert_eq!(e.exhaustive(&[]).unwrap(), (64 * 8 * (9 - steps), 0, 0));
        let variant = code.replace(" - 计数(仓 >= 线 - 1)", " - 2 * 计数(仓 >= 线 - 1)");
        let p = parse(&variant).unwrap();
        assert!(compile(&p).unwrap().audit(&[]).unwrap().failed > 0);
    }
}
