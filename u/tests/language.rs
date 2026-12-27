use ulang::{
    compile, parse,
    runtime::{Cache, Frame, render},
};
fn eval(src: &str, row: &[i64]) -> Result<Frame, String> {
    let p = parse(src)?;
    let engine = compile(&p)?;
    let mut c = Cache::new(&[], &p.spec.texts);
    engine.step(&mut c, row)
}
fn body(expr: &str) -> String {
    format!("一体 测算\n发心 \"计算\"\n行 值 = {expr}\n验 真 否则 \"失败\"\n止")
}

#[test]
fn unicode_quotes_precedence_and_comments() {
    let p=parse("\u{feff}一体 α\r\n发心 “试验 # // ”\r\n输入 总数：-9..30\r\n知 算式 = （总数 + 2）× 3 - 2 / 2\r\n行 结论 = 若(算式 ≤ 5， \"低\", \"高\") # 注释\r\n据 值 = 算式 // 注释\r\n验 值 == 5 || 值 == 8 && !假 否则 \"错\"\r\n例 0\r\n止").unwrap();
    let plan = compile(&p).unwrap();
    let mut c = Cache::new(&[], &p.spec.texts);
    for (x, text, y) in [(0, "低", 5), (1, "高", 8)] {
        let r = plan.step(&mut c, &[x]).unwrap();
        assert_eq!(r.status, 0);
        assert_eq!(p.spec.texts[r.values[0] as usize], text);
        assert_eq!(r.values[1], y);
    }
    let bad = plan.step(&mut c, &[3]).unwrap();
    assert_eq!(
        bad,
        Frame {
            status: 1,
            values: vec![]
        }
    );
}
#[test]
fn operator_semantics_and_lazy_branches() {
    for (expr, val) in [
        ("6+2*4", 14),
        ("-7 / 3", -2),
        ("-7 % 3", -1),
        ("-(5-9)", 4),
        ("最大(最小(3,2), 4)", 4),
        ("若(假, 1/0, 17)", 17),
        ("(假 && (1/0==1)) || 真", 1),
        ("真 || (1/0==1)", 1),
        ("1 < 2 && 5 > 4 && 5 >= 3 && 8 != 4 && 7 == 7", 1),
        ("-9223372036854775808", i64::MIN),
        ("\"甲\" != \"乙\"", 1),
        ("若(2 + 3*2 == 8,10,0)", 10),
    ] {
        assert_eq!(eval(&body(expr), &[]).unwrap().values, [val], "{expr}");
    }
}

#[test]
fn arithmetic_traps_are_not_ignored() {
    for ex in [
        "1/0",
        "3 % 0",
        "9223372036854775807+1",
        "-9223372036854775808-1",
        "-9223372036854775808/-1",
        "-9223372036854775808 % -1",
        "-(-9223372036854775808)",
        "10000000000*10000000000",
    ] {
        let err = eval(&body(ex), &[]).unwrap_err();
        assert!(err.contains("溢出") || err.contains("为零"), "{ex}: {err}");
    }
    let src = "一体 检查\n发心 \"顺序\"\n输入 n: 0..1\n守 n!=0 否则 \"止\"\n知 r = 1/n\n行 结果 = r\n验 结果 == 1 否则 \"不符\"\n止";
    assert_eq!(eval(src, &[0]).unwrap().status, -1);
    assert_eq!(eval(src, &[1]).unwrap().values, [1]);
    assert!(
        compile(&parse(src).unwrap())
            .unwrap()
            .explain()
            .contains("保留短路")
    );
}
#[test]
fn before_and_after_memory_domain() {
    let src = include_str!("../examples/第一句.u");
    let program = parse(src).unwrap();
    let e = compile(&program).unwrap();
    assert_eq!(e.exhaustive(&[]).unwrap(), (198, 594, 0));
    assert!(e.explain().contains("可忽略 记录"));
    assert!(e.explain().contains("保留 已见证"));
    let new = parse(&src.replace("1..99", "0..99")).unwrap();
    let fresh = compile(&new).unwrap();
    assert!(fresh.explain().contains("保留 记录"));
    assert_eq!(fresh.exhaustive(&[]).unwrap(), (199, 600, 1));
    assert_ne!(program.spec.revision, new.spec.revision);
}
#[test]
fn per_output_changes_across_every_transition() {
    let p = parse(include_str!("../examples/回读.u")).unwrap();
    let books = [
        "守真\n反身\n守真\n".to_owned(),
        "新的反身\n守真\n".to_owned(),
    ];
    let e = compile(&p).unwrap();
    assert_eq!(e.exhaustive(&books).unwrap(), (16, 48, 0));
    let bits = |i: i64| {
        [
            i & 1,
            i >> 1 & 1,
            1 + (i >> 2 & 1),
            i >> 3 & 1,
            1 + (i >> 4 & 1),
            i >> 5 & 1,
        ]
    };
    for i in 0..64 {
        for j in 0..64 {
            let mut c = Cache::new(&books, &p.spec.texts);
            let first = e.step(&mut c, &bits(i)).unwrap();
            let input = bits(j);
            let before = c.scans;
            let second = e.step(&mut c, &input).unwrap();
            let mut clean = Cache::new(&books, &p.spec.texts);
            let raw = e.direct(&mut clean, &input).unwrap();
            assert_eq!(
                render(&p.spec, &c, &second, 2),
                render(&p.spec, &clean, &raw, 2)
            );
            if input[0] == 0 || input[1] == 1 {
                assert_eq!(second.status, if input[0] == 0 { -1 } else { -2 });
                assert!(second.values.is_empty());
                for k in 0..4 {
                    assert!(c.rows(k).is_err());
                }
            } else {
                assert_eq!(second.values[4], input[4]);
                let needed = first.status != 0 || bits(i)[2..4] != input[2..4];
                assert_eq!(c.scans - before, u64::from(needed));
                let expected = match (input[2], input[3]) {
                    (1, 0) => vec![1, 3],
                    (1, 1) => vec![2],
                    (2, 0) => vec![2],
                    _ => vec![1],
                };
                assert_eq!(c.rows(second.values[0]).unwrap(), expected.as_slice());
            }
        }
    }
}
#[test]
fn evidence_updates_and_failed_checks_evict() {
    let src = include_str!("../examples/回读.u");
    let p = parse(src).unwrap();
    let e = compile(&p).unwrap();
    let books = ["守真".to_owned()];
    let mut c = Cache::new(&books, &p.spec.texts);
    let good = [1, 0, 1, 0, 1, 0];
    let mut no_match = good;
    no_match[3] = 1;
    assert_eq!(e.step(&mut c, &good).unwrap().values[1], 1);
    let mut updated = good;
    updated[4] = 2;
    assert_eq!(e.step(&mut c, &updated).unwrap().values[4], 2);
    assert_eq!(c.snapshot(), (1, 1, 0));
    let refused = e.step(&mut c, &no_match).unwrap();
    assert!(refused.status > 0 && refused.values.is_empty());
    assert!(c.rows(0).is_err());
    e.step(&mut c, &good).unwrap();
    assert_eq!(c.scans, 3);
    let mut bad = good;
    bad[2] = 2;
    assert!(e.step(&mut c, &bad).is_err());
    assert!(c.rows(0).is_err());
}
#[test]
fn non_contiguous_text_values_and_immutable_names() {
    let src = "一体 抽屉\n发心 \"匹配\"\n输入 入口: [\"甲\",\"乙\",\"丙\"]\n输入 出口: [\"丙\",\"甲\"]\n知 等同 = 入口 == 出口\n行 相符 = 等同\n验 相符 == (入口 == 出口) 否则 \"不符\"\n止";
    let p = parse(src).unwrap();
    let e = compile(&p).unwrap();
    assert_eq!(e.exhaustive(&[]).unwrap(), (6, 0, 0));
    assert_eq!(eval(src, &[2, 0]).unwrap().values, [0]);
    assert!(eval(src, &[0, 1]).is_err());
    assert!(eval(src, &[2, 2, 2]).is_err());
}
#[test]
fn diagnostics_and_boundaries() {
    let cases = [
        "输入 n: 4..2\n行 x = n",
        "输入 n: [\"甲\",\"甲\"]\n行 x = 5",
        "知 x = 1\n行 x = 2",
        "行 x = y\n知 y = 3",
        "行 x = 23\n输入 a: 布尔",
        "行 x = \"x\" + 1",
        "行 x = 1 && 真",
        "行 x = 若(真,1,假)",
        "行 x = 9223372036854775808",
        "行 x = 查行(1,2)",
        "知 a = 行数(查行(1,\"A\"))\n行 x = a",
        "行 x = 假 == 1",
        "行 x = (2",
        "行 x = 1 = 1",
        "行 x = 4 ^ 2",
        "行 x = 未知(2)",
        "行 x = \"未闭合",
        "行 x = 若(真,1)",
        "行 止 = 1",
        "行 x = \"\\q\"",
        "守 2 否则 \"否\"\n行 x = 0",
    ];
    for line in cases {
        let src = format!("一体 错误\n发心 \"定位\"\n{line}\n验 真 否则 \"错误\"\n止");
        assert!(parse(&src).unwrap_err().contains("行"), "{line}");
    }
    for src in [
        "",
        "一体 一\n发心 \"缺验\"\n行 结果 = 1\n止",
        "止",
        "一体 一\n发心 \"缺行\"\n验 真 否则 \"错\"\n止",
    ] {
        assert!(parse(src).is_err());
    }
    assert!(parse(&body("2").replace("止", "止\n行 余 = 2")).is_err());
    assert!(parse(&body("2").replace("验 真", "验 1")).is_err());
    assert!(parse(&body("2").replace("止", "例 1\n止")).is_err());
}
#[test]
fn limit_degrades_to_direct_and_i64_bounds_work() {
    for (input, lo, hi) in [
        (
            "9223372036854775805..9223372036854775807",
            i64::MAX - 2,
            i64::MAX,
        ),
        (
            "-9223372036854775808..-9223372036854775806",
            i64::MIN,
            i64::MIN + 2,
        ),
    ] {
        let s = format!(
            "一体 边界\n发心 \"边界\"\n输入 x: {input}\n知 y = x\n行 结果 = y\n验 结果 == x 否则 \"错\"\n止"
        );
        let p = parse(&s).unwrap();
        let engine = compile(&p).unwrap();
        assert_eq!(engine.exhaustive(&[]).unwrap(), (3, 0, 0));
        for v in [lo, hi] {
            assert_eq!(eval(&s, &[v]).unwrap().values, [v]);
        }
    }
    let p = parse(include_str!("../examples/裁切.u")).unwrap();
    let e = compile(&p).unwrap();
    assert!(e.explain().contains("范围较大"));
    assert!(e.exhaustive(&[]).is_err());
}
#[test]
fn guards_dominate_lookups_even_without_docs() {
    let s = include_str!("../examples/回读.u");
    assert_eq!(eval(s, &[0, 1, 1, 1, 1, 1]).unwrap().status, -1);
    assert_eq!(eval(s, &[1, 1, 1, 1, 1, 1]).unwrap().status, -2);
    assert!(eval(s, &[1, 0, 1, 1, 1, 1]).is_err());
}
