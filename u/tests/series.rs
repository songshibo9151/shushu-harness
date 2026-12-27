use ulang::runtime::{Cache, Opt, Policy, Store};
use ulang::{compile, parse, study};

const PORT: &str = include_str!("../examples/全港调拨.u");
const SWITCH: &str = include_str!("../examples/反身换路.u");
const SMALL: &str = include_str!("../examples/双仓验收.u");
const WIDTH: &str = include_str!("../examples/行宽预演.u");

#[test]
fn each_event_is_one_transaction() {
    let p = parse(PORT).unwrap();
    assert_eq!(p.spec.series.as_ref().unwrap().keys.len(), 1);
    let e = compile(&p).unwrap();
    let mut c = Cache::new(&[], &[]);
    let mut row = [1, 0, 1, 2, 7, 5, 100, 1];
    assert_eq!(e.step(&mut c, &row).unwrap().values, [20, 4, 32, 1]);
    row[4] = 0;
    row[6] = 1;
    let failed = e.step(&mut c, &row).unwrap();
    assert_eq!(failed.status, 2);
    assert!(failed.values.is_empty());
    assert_eq!(c.pool.as_ref().unwrap().counts.declined, 1);
    assert_eq!(c.pool.as_ref().unwrap().route(), "待计算");
    row[1] = 1;
    row[3] = 5;
    assert_eq!(e.step(&mut c, &row).unwrap().status, -2);
    row[1] = 0;
    assert!(e.step(&mut c, &row).unwrap_err().contains("下标"));
    row[2] = 0;
    row[6] = 100;
    row[7] = 99;
    assert_eq!(e.step(&mut c, &row).unwrap().values, [20, 4, 32, 99]);
    let s = c.pool.as_ref().unwrap();
    assert_eq!(s.values(), [8, 7, 5, 12]);
    assert_eq!((s.counts.writes, s.counts.stops), (1, 3));
}

#[test]
fn independent_oracle_covers_stops_misses_and_recovery() {
    check_mixed_events(137, false);
    check_mixed_events(809, true);
}
fn check_mixed_events(n: usize, may_promote: bool) {
    let p = parse(PORT).unwrap();
    let e = compile(&p).unwrap();
    let mut data = (0..n).map(|i| (i * 997 % 4096) as u16).collect::<Vec<_>>();
    let mut engines = Vec::new();
    for policy in [Policy::Auto, Policy::Delta, Policy::Tree, Policy::Scan] {
        for every in [0, 1, 17] {
            let mut c = Cache::new(&[], &[]);
            c.pool = Some(Box::new(
                Store::new(data.clone(), 4095, true, policy, every).unwrap(),
            ));
            engines.push(c);
        }
    }
    for seq in 1..=2048i64 {
        let at = (seq as usize * 57) % data.len();
        let val = (seq * 31 % 4096) as u16;
        let limit = match seq % 11 {
            0 => 0,
            1 => 4096,
            2..=6 => 1030,
            _ => seq * 97 % 4097,
        };
        let permitted = seq % 51 != 0;
        let reversed = seq % 37 == 0;
        let writes = seq % 5 != 0;
        let budget = if seq % 43 == 0 {
            500
        } else {
            1_000_000_000_000
        };
        let row = [
            permitted as i64,
            reversed as i64,
            writes as i64,
            at as i64 + 1,
            i64::from(val),
            limit,
            budget,
            seq,
        ];
        let mut fresh = data.clone();
        if writes {
            fresh[at] = val;
        }
        let cap: i64 = fresh.iter().map(|&v| i64::from(v).min(limit)).sum();
        let ge = fresh.iter().filter(|&&v| i64::from(v) >= limit).count() as i64;
        let total: i64 = fresh.iter().map(|&v| i64::from(v)).sum();
        let status = if !permitted {
            -1
        } else if reversed {
            -2
        } else if cap > budget {
            2
        } else {
            0
        };
        if status == 0 {
            data = fresh;
        }
        for c in &mut engines {
            let got = e.step(c, &row).unwrap();
            assert_eq!(got.status, status);
            if status == 0 {
                assert_eq!(got.values, [cap, ge, total, seq]);
            } else {
                assert!(got.values.is_empty());
            }
            let s = c.pool.as_ref().unwrap();
            assert_eq!(s.values(), data);
            assert_eq!(s.counts.fallbacks, 0);
        }
    }
    let builds = engines[0].pool.as_ref().unwrap().counts.builds;
    if may_promote {
        assert!(builds > 1);
    } else {
        assert_eq!(builds, 0);
    }
}

#[test]
fn scan_to_index_to_delta_then_revoke_and_rebuild() {
    let p = parse(SWITCH).unwrap();
    let e = compile(&p).unwrap();
    let mut ctx = Cache::new(&[], &[]);
    for row in &p.spec.examples {
        e.step(&mut ctx, row).unwrap();
    }
    let s = ctx.pool.as_ref().unwrap();
    assert_eq!(s.route(), "动态索引");
    assert_eq!(
        (s.counts.visits, s.counts.audits, s.counts.builds),
        (96, 1, 1)
    );
    for i in 1..=64 {
        e.step(&mut ctx, &[1, 1, i % 2, 3]).unwrap();
    }
    let s = ctx.pool.as_ref().unwrap();
    assert_eq!(s.route(), "单点增量");
    assert_eq!((s.counts.releases, s.counts.audits), (1, 2));
    ctx.clear();
    for i in 0..8 {
        e.step(&mut ctx, &[0, 1, 1, i]).unwrap();
    }
    assert_eq!(ctx.pool.as_ref().unwrap().counts.builds, 1);
    e.step(&mut ctx, &[0, 1, 1, 8]).unwrap();
    assert_eq!(ctx.pool.as_ref().unwrap().counts.builds, 2);
}

#[test]
fn readonly_prefix_and_multiple_keys_include_ties_and_extremes() {
    let code=WIDTH.replace("据 当前版本 = 版本","据 当前版本 = 版本\n据 正数 = 计数(行长 >= 1)\n据 空行 = 计数(行长 < 1)\n据 截余 = 求和(超出(行长, 0))\n据 无人 = 计数(行长 >= 65535)");
    let p = parse(&code).unwrap();
    assert_eq!(p.spec.series.as_ref().unwrap().keys.len(), 4);
    let e = compile(&p).unwrap();
    let mut c = Cache::new(&[], &[]);
    c.pool = Some(Box::new(
        Store::new(vec![0, 1, 2, 1023], 1023, false, Policy::Tree, 0).unwrap(),
    ));
    for cap in 0..=1024 {
        let got = e.step(&mut c, &[cap, 55]).unwrap();
        let sum = cap.min(1) + cap.min(2) + cap.min(1023);
        let n = i64::from(cap == 0)
            + i64::from(cap <= 1)
            + i64::from(cap <= 2)
            + i64::from(cap <= 1023);
        assert_eq!(got.values, [sum, n, 1026 - sum, 1026, 55, 3, 1, 1026, 0]);
    }
    assert_eq!(c.pool.as_ref().unwrap().route(), "静态前缀");
}

#[test]
fn zero_and_maximum_domain_are_exact() {
    for max in [0u16, 65535] {
        let code = format!(
            "一体 常量\n发心 \"求总量\"\n集合 数: 0..{max}\n初值 0, {max}, {max}\n行 结果 = 求和(数)\n据 长度 = 项数(数)\n验 结果 >= 0 否则 \"错误\"\n止"
        );
        let p = parse(&code).unwrap();
        let e = compile(&p).unwrap();
        let mut c = Cache::new(&[], &[]);
        c.bind(
            &p.spec,
            &Opt {
                policy: Some(Policy::Tree),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(e.step(&mut c, &[]).unwrap().values, [2 * i64::from(max), 3]);
    }
    assert!(Store::new(vec![], 1, false, Policy::Scan, 0).is_err());
    assert!(Store::new(vec![2], 1, false, Policy::Scan, 0).is_err());
}

#[test]
fn errors_after_proposal_cannot_leak_changes() {
    let source = PORT.replace("行 可发量 = 可调", "行 可发量 = 可调 / (批次 - 1)");
    let p = parse(&source).unwrap();
    let e = compile(&p).unwrap();
    let mut c = Cache::new(&[], &[]);
    assert!(e.step(&mut c, &[1, 0, 1, 1, 4, 5, 100, 1]).is_err());
    assert_eq!(c.pool.as_ref().unwrap().values(), [8, 2, 5, 12]);
    assert_eq!(
        e.step(&mut c, &[1, 0, 0, 1, 0, 5, 100, 2]).unwrap().values,
        [17, 3, 27, 2]
    );
}

#[test]
fn proof_includes_mutable_prestates_and_supplies_a_witness() {
    let p = parse(SMALL).unwrap();
    let a = compile(&p).unwrap().audit(&[]).unwrap();
    assert_eq!((a.accepted, a.stopped, a.failed), (432, 432, 0));
    let bad = parse(&SMALL.replace("调拨 + 留存 == 原量", "原量 > 0")).unwrap();
    let a = compile(&bad).unwrap().audit(&[]).unwrap();
    let witness = a.counterexample.unwrap();
    assert!(witness.contains("\n初值 0, 0\n例 真, 假, 1, 0, 0"));
    assert_eq!(a.accepted + a.stopped + a.failed, 864);
    assert!(compile(&parse(PORT).unwrap()).unwrap().audit(&[]).is_err());
}

#[test]
fn invalid_declarations_reject_before_execution() {
    for (from, to) in [
        ("0..4095\n初值", "1..4095\n初值"),
        ("初值 8", "初值 4096"),
        ("新库存: 0..4095", "新库存: 0..4096"),
        ("每仓上限: 0..4096", "每仓上限: -1..4096"),
        ("守 获准", "守 求和(库存) > 0"),
        ("当 有变更", "当 仓号"),
        ("库存[仓号]", "库存[获准]"),
        ("库存[仓号]", "其他[仓号]"),
        ("库存 >=", "库存 =="),
        ("最小(库存", "最小(总数"),
        ("当 有变更", "当 有变更\n变更 库存[仓号] = 新库存 当 有变更"),
        ("当 有变更", "当 有变更\n守 获准 否则 \"晚了\""),
        ("输入 批次", "输入 库存"),
        (
            "知 达线",
            "知 多 = 计数(库存 < 1)+计数(库存 < 2)+计数(库存 < 3)+计数(库存 < 4)+计数(库存 < 5)+计数(库存 < 6)+计数(库存 < 7)+计数(库存 < 8)\n知 达线",
        ),
    ] {
        assert!(
            parse(&PORT.replace(from, to)).is_err(),
            "unexpectedly accepted {to}"
        );
    }
}

#[test]
fn learning_refuses_failed_or_wholly_stopped_histories() {
    for s in [
        PORT.replace("5, 100, 2", "5, 1, 2"),
        PORT.replace("例 真,", "例 假,"),
    ] {
        assert!(
            study(&parse(&s).unwrap(), &Opt::default())
                .unwrap()
                .1
                .is_none()
        );
    }
    assert!(
        study(
            &parse(include_str!("../examples/第一句.u")).unwrap(),
            &Opt::default()
        )
        .is_err()
    );
    let (_, hint) = study(&parse(SWITCH).unwrap(), &Opt::default()).unwrap();
    assert!(hint.unwrap().ends_with(" 32 提前建索引\n"));
}
