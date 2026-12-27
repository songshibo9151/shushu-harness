use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};
const CMD: &str = env!("CARGO_BIN_EXE_ulang");
static COUNT: AtomicUsize = AtomicUsize::new(0);
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "u-cli-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self, s: &str) -> String {
        self.0.join(s).to_str().unwrap().to_owned()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn check(out: Output, code: i32) -> Output {
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}
fn cli(args: &[&str], code: i32) -> Output {
    check(Command::new(CMD).args(args).output().unwrap(), code)
}
fn text(o: Output) -> String {
    String::from_utf8(o.stdout).unwrap()
}
fn native_compare(src: &str, args: &[&str], code: i32) {
    let tmp = Scratch::new();
    let path = tmp.path("新的 可执行文件");
    cli(&["build", src, "-o", &path], 0);
    let mut verify = vec!["verify", src];
    verify.extend(args);
    let expected = cli(&verify, code);
    let compiled = check(Command::new(&path).args(args).output().unwrap(), code);
    assert_eq!(compiled.stdout, expected.stdout, "{src}");
    let mut run = vec!["run", src];
    run.extend(args);
    let fast = cli(&run, code);
    assert_eq!(compiled.stderr, fast.stderr, "{src}");
    assert_eq!(compiled.stdout, fast.stdout, "{src}");
    cli(&["build", src, "-o", &path], 2);
    assert!(Path::new(&path).is_file());
}
#[test]
fn native_matches_all_examples() {
    for (file, code) in [("第一句", 0), ("晶翼港", 0), ("裁切", 0), ("验收拦截", 3)] {
        native_compare(&format!("examples/{file}.u"), &["--trace"], code);
    }
    native_compare(
        "examples/回读.u",
        &[
            "--doc",
            "examples/data/卷一.txt",
            "--doc",
            "examples/data/卷二.txt",
            "--stats",
        ],
        0,
    );
}
#[test]
fn third_version_native_joins_ranks_and_witnesses() {
    for (name, exit) in [
        ("四岗合算", 0),
        ("跨档推演", 0),
        ("划线清点", 0),
        ("独立复点", 0),
        ("预算见底", 3),
        ("保障判断", 0),
    ] {
        native_compare(
            &format!("examples/{name}.u"),
            &["--stats", "--plan", "bank"],
            exit,
        );
    }
}
#[test]
fn native_time_profile_contains_only_plan_and_dimensions() {
    let tmp = Scratch::new();
    let path = tmp.path("临时程序");
    let profile = tmp.path("训练结果.uc");
    let src = "examples/四岗合算.u";
    cli(&["build", src, "-o", &path], 0);
    let run = |args: &[&str], code| check(Command::new(&path).args(args).output().unwrap(), code);
    let report = text(run(&["--tune", "-o", &profile], 0));
    for name in ["auto", "bank", "scan", "delta", "tree"] {
        assert!(report.contains(&format!("{name} · 中位 ")))
    }
    let raw = fs::read_to_string(&profile).unwrap();
    assert!(raw.starts_with("U3-COST-1 u03-") && raw.split_whitespace().count() == 4);
    assert_eq!(
        run(&["--profile", &profile], 0).stdout,
        cli(&["verify", src], 0).stdout
    );
    run(&["--profile", &profile, "--plan", "auto"], 2);
    run(&["--tune", "-o", &profile], 2);
    assert_eq!(raw, fs::read_to_string(&profile).unwrap());
    cli(&["run", "examples/全港调拨.u", "--profile", &profile], 2);
    let base = tmp.path("三项.txt");
    fs::write(&base, "9 1 4").unwrap();
    run(&["--profile", &profile, "--base", &base], 2);
    fs::write(&profile, raw.trim_end().to_owned() + " unexpected\n").unwrap();
    run(&["--profile", &profile], 2);
}
#[test]
fn interleaving_accepts_named_events_and_stops_unknowns() {
    let tmp = Scratch::new();
    let tsv = tmp.path("工单.tsv");
    let args = [
        "share",
        "examples/全港调拨.u",
        "examples/独立复点.u",
        "--verify",
        "--input",
        &tsv,
        "--trace",
    ];
    fs::write(&tsv,"全港调拨\t获准=真\t已撤回=假\t有变更=真\t仓号=2\t新库存=7\t每仓上限=5\t许可总量=60\t批次=1\n独立复点\t允许复点=真\t限额=5\n").unwrap();
    let got = cli(&args, 0);
    assert!(
        String::from_utf8(got.stdout)
            .unwrap()
            .contains("\"现存\":32")
    );
    assert!(
        String::from_utf8(got.stderr)
            .unwrap()
            .contains("共用 #2 · 独立复点 · 复用 1")
    );
    for invalid in [
        "独立复点\t限额=5\t允许复点=真",
        "未知程序\t允许复点=假",
        "独立复点\t允许复点=真\t限额=999999",
    ] {
        fs::write(&tsv, invalid).unwrap();
        assert!(cli(&args, 2).stdout.is_empty());
    }
}
#[test]
fn input_parser_preserves_unicode_and_range_checks() {
    let tmp = Scratch::new();
    let base = tmp.path("数据");
    let args = ["verify", "examples/全港调拨.u", "--base", &base];
    for text in [
        "8\t0002  5\r\n12",
        "\u{feff}+8  2\u{2000}5 12",
        "008 02 5 12   \n",
    ] {
        fs::write(&base, text).unwrap();
        assert!(
            String::from_utf8(cli(&args, 0).stdout)
                .unwrap()
                .contains("\"总库存\":27")
        )
    }
    for text in ["", "  \t", "4096 5 9", "-1 0", "18446744073709551616", "9x"] {
        fs::write(&base, text).unwrap();
        cli(&args, 2);
    }
}
#[test]
fn user_authored_native_arithmetic_and_text() {
    let tmp = Scratch::new();
    let path = tmp.path("新原稿.u");
    fs::write(
        &path,
        r#"
一体 独立
发心 "从头写的程序"
输入 偏移: -9223372036854775808..-9223372036854775806
输入 标记: ["起", "丙","甲"]
输入 颜色: ["甲","丙"]
输入 深度: -128..127
输入 份数: 0..250
知 首位 = 偏移 + 9223372036854775807
知 关系 = 若(标记 == 颜色, "同", "不\"同")
知 得分 = 深度 * 200
知 差值 = 若(份数 == 0, 0, 700 / 份数)
行 表述 = 若(首位 < 0 && 标记 == "起", "是\\否", 关系)
行 合计 = (得分 + 份数 * 3) % 503
据 索引 = 最大(首位, 差值)
验 索引 >= 0 && 份数>=0 否则 "反例"
例 -9223372036854775808, "起", "甲", -128, 0
例 -9223372036854775807, "丙", "甲", 127, 4
例 -9223372036854775806, "丙", "丙", -3, 250
止
"#,
    )
    .unwrap();
    native_compare(&path, &["--trace"], 0);
    let result = text(cli(&["run", &path], 0));
    assert!(
        result.contains("是\\\\否") && result.contains("不\\\"同") && result.contains("\"同\"")
    );
}
#[test]
fn starting_program_and_change_of_mind() {
    let t = Scratch::new();
    let path = t.path("我写的.u");
    cli(&["new", &path], 0);
    cli(&["new", &path], 2);
    let first = text(cli(&["run", &path], 0));
    assert!(first.contains("\"实付\":90"));
    let new = fs::read_to_string(&path)
        .unwrap()
        .replace("原价 * 9", "原价 * 8");
    fs::write(&path, new).unwrap();
    let after = text(cli(&["verify", &path], 0));
    assert!(after.contains("\"实付\":80"));
    assert_ne!(first, after);
}
#[test]
fn stream_checked_and_failed_data_is_hidden() {
    let mut child = Command::new(CMD)
        .args(["run", "examples/验收拦截.u", "--input", "-", "--trace"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all("计划\t实收\n3\t3\n1000\t859\n1\t1\n".as_bytes())
        .unwrap();
    let out = check(child.wait_with_output().unwrap(), 3);
    let lines = text(out);
    assert_eq!(lines.lines().count(), 3);
    let rejected = lines.lines().nth(1).unwrap();
    for fragment in ["1000", "859", "\"行\"", "\"据\""] {
        assert!(!rejected.contains(fragment));
    }
    assert!(rejected.contains("未通过"));
    assert!(lines.lines().last().unwrap().contains("兑现"));
}
#[test]
fn rejects_bad_tsv_and_checks_header() {
    let tmp = Scratch::new();
    let path = tmp.path("输入");
    for data in [
        "",
        "实收\t计划\n0\t0",
        "计划\t实收\n",
        "计划\t实收\n5",
        "计划\t实收\n-1\t-1",
        "计划\t实收\n0\t1\t2",
    ] {
        fs::write(&path, data).unwrap();
        assert!(
            cli(&["run", "examples/验收拦截.u", "--input", &path], 2)
                .stdout
                .is_empty()
        );
    }
}
#[test]
fn finite_check_rejects_vacuous_success() {
    let tmp = Scratch::new();
    let path = tmp.path("止.u");
    fs::write(
        &path,
        "一体 测试\n发心 \"休息\"\n守 假 否则 \"不许\"\n行 y = 1\n验 真 否则 \"失败\"\n止",
    )
    .unwrap();
    cli(&["prove", &path], 3);
    cli(&["prove", "examples/裁切.u"], 2);
    cli(&["prove", "examples/第一句.u"], 0);
}
#[test]
fn failing_contract_gives_a_replayable_example() {
    let t = Scratch::new();
    let path = t.path("反例.u");
    let changed = include_str!("../examples/第一句.u").replace("1..99", "0..99");
    fs::write(&path, &changed).unwrap();
    let report = text(cli(&["prove", &path], 3));
    assert!(report.contains("未通过 1") && report.contains("首个反例"));
    let witness = report.lines().last().unwrap();
    assert_eq!(witness, "例 真, 假, 真, 0");
    fs::write(&path, changed.replace("\n止", &format!("\n{witness}\n止"))).unwrap();
    let replies = text(cli(&["verify", &path], 3));
    let last = replies.lines().last().unwrap();
    assert!(last.contains("未通过") && !last.contains("\"行\"") && !last.contains("\"据\""));
}

#[test]
fn native_error_and_no_overwrite() {
    let tmp = Scratch::new();
    let path = tmp.path("止.u");
    let to = tmp.path("x");
    let source = "一体 报错\n发心 \"算术失败必须停止\"\n知 未用 = 10 / 0\n行 结果 = 4\n验 真 否则 \"否\"\n止";
    fs::write(&path, source).unwrap();
    cli(&["build", &path, "-o", &path], 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    cli(&["build", &path, "-o", &to], 0);
    let a = cli(&["run", &path], 2);
    let b = check(Command::new(&to).output().unwrap(), 2);
    for v in [a, b] {
        assert!(v.stdout.is_empty());
        assert!(String::from_utf8_lossy(&v.stderr).contains("除数为零"));
    }
}

#[test]
fn learn_is_an_explicit_hint_never_a_snapshot() {
    let tmp = Scratch::new();
    let hint = tmp.path("经验.up");
    let other = tmp.path("其他.txt");
    let program = "examples/反身换路.u";
    let args = ["learn", program, "-o", &hint];
    cli(&args, 0);
    let contents = fs::read_to_string(&hint).unwrap();
    assert!(contents.starts_with("U3-PRIOR-1 u03-") && contents.ends_with(" 32 提前建索引\n"));
    assert_eq!(contents.split_whitespace().count(), 4);
    cli(&args, 2);
    assert_eq!(fs::read_to_string(&hint).unwrap(), contents);
    fs::write(&other, "0 ".repeat(32)).unwrap();
    let flags = ["--base", &other, "--advice", &hint, "--trace"];
    native_compare(program, &flags, 0);
    let a = cli(
        &[
            "verify", program, "--base", &other, "--advice", &hint, "--stats",
        ],
        0,
    );
    let b = cli(&["verify", program, "--base", &other, "--plan", "scan"], 0);
    assert_eq!(a.stdout, b.stdout);
    assert!(
        String::from_utf8_lossy(&a.stdout)
            .lines()
            .next()
            .unwrap()
            .contains("\"总量\":0")
    );
    assert!(String::from_utf8_lossy(&a.stderr).contains("采用起步经验 · 提前建索引"));
    cli(&["verify", program, "--advice", &hint, "--plan", "tree"], 2);
    fs::write(&other, "0 ".repeat(31)).unwrap();
    cli(&["run", program, "--base", &other, "--advice", &hint], 2);
    let changed = tmp.path("改.u");
    fs::write(
        &changed,
        include_str!("../examples/反身换路.u").replace("风向变化", "变动"),
    )
    .unwrap();
    cli(&["run", &changed, "--advice", &hint], 2);
    fs::write(&hint, contents + "未知内容").unwrap();
    cli(&["verify", program, "--advice", &hint], 2);
    let fail = tmp.path("不学习.u");
    fs::write(
        &fail,
        include_str!("../examples/反身换路.u").replace("可领取 <= 总量", "可领取 < 0"),
    )
    .unwrap();
    let out = tmp.path("不应产生.up");
    cli(&["learn", &fail, "-o", &out], 3);
    assert!(!Path::new(&out).exists());
}

#[test]
fn set_options_and_inputs_obey_domains() {
    let tmp = Scratch::new();
    let path = tmp.path("初始.dat");
    for input in ["", "1,3", "0 -1", "4 4096", "5 假"] {
        fs::write(&path, input).unwrap();
        cli(&["run", "examples/全港调拨.u", "--base", &path], 2);
    }
    for args in [
        ["--plan", "guess"],
        ["--audit-every", "0"],
        ["--audit-every", "-3"],
    ] {
        cli(&["run", "examples/全港调拨.u", args[0], args[1]], 2);
    }
    cli(&["run", "examples/第一句.u", "--plan", "scan"], 2);
    cli(&["learn", "examples/全港调拨.u", "--plan", "auto"], 2);
    cli(&["prove", "examples/全港调拨.u", "--base", &path], 2);
    let src = tmp.path("无初值.u");
    fs::write(
        &src,
        include_str!("../examples/全港调拨.u").replace("初值 8, 2, 5, 12", ""),
    )
    .unwrap();
    cli(&["verify", &src], 2);
    fs::write(&path, "\u{feff}8 2\n5 12\n").unwrap();
    let out = text(cli(&["verify", &src, "--base", &path], 0));
    assert!(out.contains("\"可发量\":17") && out.contains("\"总库存\":32"));
}

#[test]
fn set_native_matches_verified_vm_across_plans_and_rollback() {
    let t = Scratch::new();
    let path = t.path("三阈值.u");
    let full = include_str!("../examples/全港调拨.u");
    fs::write(
        &path,
        full.replace(
            "据 确认号 = 批次",
            "据 确认号 = 批次\n据 不足 = 计数(库存 < 5)\n据 超出值 = 求和(超出(库存, 3))",
        )
        .replace("5, 100, 2", "5, 19, 2"),
    )
    .unwrap();
    native_compare(
        &path,
        &["--plan", "tree", "--trace", "--audit-every", "1"],
        3,
    );
    native_compare("examples/反身换路.u", &["--trace"], 0);
    native_compare("examples/行宽预演.u", &["--plan", "tree", "--stats"], 0);
    native_compare("examples/双仓验收.u", &["--plan", "delta", "--stats"], 0);
    let out = text(cli(&["verify", &path], 3));
    let bad = out.lines().nth(1).unwrap();
    assert!(bad.contains("调拨超预算") && !bad.contains("\"行\"") && !bad.contains("\"据\""));
    assert!(out.lines().nth(2).unwrap().contains("\"总库存\":27"));
}

#[test]
fn user_authored_mixed_terms_validate_every_native_step() {
    use std::fmt::Write as _;
    let t = Scratch::new();
    let rule = t.path("备课.u");
    let binary = t.path("备课");
    let initial = t.path("初始完成度");
    let events = t.path("复习顺序.tsv");
    let src = r#"
一体 复习
发心 "只更新当次复习的课，讲义改变不应丢掉之前的进度"
集合 进度: 0..100
输入 可读: 布尔
输入 记录: 布尔
输入 节次: 1..257
输入 成绩: 0..100
输入 目标: 0..110
输入 温习线: 0..100
输入 卷: 1..2
输入 词: ["守真","反身"]
输入 认可: 布尔
守 可读 否则 "无权访问"
变更 进度[节次] = 成绩 当 记录
知 已达 = 计数(进度 >= 目标)
知 件数 = 项数(进度)
知 总计 = 求和(进度)
知 查到 = 计数(进度 < 温习线)
知 有效 = 求和(最小(进度, 目标))
行 达标数 = 已达
行 需温习 = 查到
行 待补 = 目标 * 件数 - 有效
行 位置 = 查行(卷, 词)
据 字段数 = 行数(位置)
据 合计 = 总计
据 比例 = 若(目标 == 0, 100, 有效 * 100 / (目标 * 件数))
据 通过 = 计数(进度 >= 60)
验 有效 + 求和(超出(进度, 目标)) == 合计 && 比例 <= 100 否则 "数目不守恒"
验 认可 否则 "本次不采用"
止
"#;
    fs::write(&rule, src).unwrap();
    let mut base = String::new();
    for i in 0..257 {
        writeln!(base, "{}", i * 53 % 101).unwrap();
    }
    fs::write(&initial, base).unwrap();
    let mut rows = "可读\t记录\t节次\t成绩\t目标\t温习线\t卷\t词\t认可\n".to_owned();
    for i in 1..=1024 {
        writeln!(
            rows,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            i32::from(i % 47 != 0),
            i32::from(i % 3 != 0),
            1 + i * 13 % 257,
            i * 5 % 101,
            i * 7 % 111,
            if i % 5 == 0 { 60 } else { i * 19 % 101 },
            1 + i % 2,
            if i % 3 == 0 { "守真" } else { "反身" },
            i32::from(i % 61 != 0)
        )
        .unwrap();
    }
    fs::write(&events, rows).unwrap();
    let options = [
        "--base",
        &initial,
        "--input",
        &events,
        "--doc",
        "examples/data/卷一.txt",
        "--doc",
        "examples/data/卷二.txt",
        "--stats",
    ];
    cli(&["build", &rule, "-o", &binary], 0);
    let mut compare = vec!["verify", &rule];
    compare.extend(options);
    let expected = cli(&compare, 3);
    assert_eq!(
        expected.stdout.iter().filter(|&&b| b == b'\n').count(),
        1024
    );
    for mode in ["auto", "tree", "delta", "scan"] {
        let out = check(
            Command::new(&binary)
                .args(options)
                .args(["--plan", mode, "--audit-every", "7"])
                .output()
                .unwrap(),
            3,
        );
        assert_eq!(expected.stdout, out.stdout, "{mode}");
        let log = String::from_utf8(out.stderr).unwrap();
        assert!(log.contains("回退 0") && log.contains("放弃修改"));
    }
}

#[test]
fn single_group_native_audit_and_cooldown() {
    use std::fmt::Write as _;
    let t = Scratch::new();
    let events = t.path("阶段.tsv");
    let prog = t.path("阶段.u");
    let code = include_str!("../examples/反身换路.u")
        .replace("验 可领取 <= 总量", "验 可领取 <= 总量 && 上限 != 0");
    fs::write(&prog, code).unwrap();
    let mut data = "更新\t位置\t新数\t上限\n".to_owned();
    for i in 0..8192 {
        let cap = match i % 256 {
            0 => 0,
            1..=96 => 5,
            97..=160 => i % 16 + 1,
            _ => 13,
        };
        writeln!(data, "真\t{}\t{}\t{cap}", 1 + i % 32, i / 32 % 16).unwrap();
    }
    fs::write(&events, data).unwrap();
    native_compare(&prog, &["--input", &events, "--stats"], 3);
    let out = cli(&["run", &prog, "--input", &events, "--stats"], 3);
    let log = String::from_utf8(out.stderr).unwrap();
    assert!(log.contains("释放 32") && log.contains("升级 32"), "{log}");
    assert!(log.contains("未通过 32") && log.contains("回退 0"), "{log}");
}

#[test]
fn missing_initialization_and_overflow_remain_fatal() {
    let t = Scratch::new();
    let p = t.path("越界.u");
    let source = include_str!("../examples/全港调拨.u");
    fs::write(
        &p,
        source.replace("行 可发量 = 可调", "行 可发量 = 可调 + 9223372036854775807"),
    )
    .unwrap();
    let executable = t.path("越界");
    cli(&["build", &p, "-o", &executable], 0);
    for out in [
        cli(&["verify", &p], 2),
        check(Command::new(&executable).output().unwrap(), 2),
    ] {
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("溢出"));
    }
    fs::write(&p, source.replace("初值 8, 2, 5, 12", "")).unwrap();
    cli(&["run", &p], 2);
    cli(&["prove", &p], 2);
}
