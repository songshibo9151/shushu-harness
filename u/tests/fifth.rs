use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

const U: &str = env!("CARGO_BIN_EXE_ulang");
const CHECK: &str = env!("CARGO_BIN_EXE_ucheck");
const TOY: &str = include_str!("../examples/三列推演.u");
const FEE: &str = include_str!("../examples/轮值结算.u");
const FORMULA: &str = "L5|3|-5:2,-2:-5|-3:2,-2:4,-1:6,0:3";
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new(source: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "U5 独立校验 {} {}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("源.u"), source).unwrap();
        Self(dir)
    }
    fn write(&self, name: &str, file: &str) {
        fs::write(self.0.join(name), file).unwrap()
    }
    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn run(&self, exe: &str, args: &[&str], expected: i32) -> (String, String) {
        let output = Command::new(exe)
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        let log = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(expected), "{args:?} · {log}");
        (String::from_utf8(output.stdout).unwrap(), log)
    }
    fn derive(&self) -> String {
        self.run(U, &["evolve", "源.u", "-o", "凭据.u5"], 0).0
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn a_compact_search_rule_generalizes_to_a_separate_program() {
    let t = Temp::new(FEE);
    t.write("甲", include_str!("../examples/五日单.u"));
    t.write("乙", include_str!("../examples/七日单.u"));
    t.run(U, &["forge", "甲", "乙", "-o", "规则"], 0);
    assert_eq!(t.read("规则"), "U5-SEARCH-1\n-1 -1 -p\n");
    let args = [
        "evolve",
        "源.u",
        "--rules",
        "规则",
        "--rounds",
        "1",
        "-o",
        "凭据.u5",
    ];
    let learned = t.run(U, &args, 0).0;
    assert!(learned.contains("采用第 1 轮 -1 -1 -11"));
    let original = t.read("凭据.u5");
    t.run(U, &args, 2);
    assert_eq!(original, t.read("凭据.u5"));
    let cold = t.run(U, &["evolve", "源.u", "--rounds", "1"], 0).0;
    assert!(cold.contains("未采用稀疏递推"));
    t.write("规则", "U5-SEARCH-1\n-1 -1 -999\n");
    t.run(U, &args[..6], 2);
    t.run(U, &["forge", "甲", "甲", "-o", "new"], 2);
    assert!(!t.0.join("new").exists());
    t.run(CHECK, &["源.u", "凭据.u5"], 0);
}
#[test]
fn independent_consumer_rejects_false_or_stale_evidence() {
    let t = Temp::new(TOY);
    let log = t.derive();
    assert!(log.contains(&t.run(CHECK, &["源.u", "凭据.u5"], 0).0));
    assert!(
        t.run(CHECK, &["源.u", "凭据.u5", "--law", FORMULA], 0)
            .0
            .contains("通过")
    );
    for x in [
        FORMULA.replace("2:-5", "2:-4"),
        FORMULA.replace("0:3", "0:2"),
        "".to_owned(),
    ] {
        t.run(CHECK, &["源.u", "凭据.u5", "--law", &x], 2);
        t.run(CHECK, &["源.u", "凭据.u5", "--law-smt", &x], 2);
    }
    assert!(
        t.run(CHECK, &["源.u", "凭据.u5", "--law-smt", FORMULA], 0)
            .0
            .contains("integral-answer")
    );
    let doc = t.read("凭据.u5");
    t.write("坏证", &doc.replace("at 2 1 -1", "at 2 1 -2"));
    t.run(CHECK, &["源.u", "坏证"], 2);
    t.run(U, &["build", "源.u", "--evolve", "坏证", "-o", "误发"], 2);
    assert!(!t.0.join("误发").exists());
    t.write("源.u", &TOY.replace("回看 6", "回看 7"));
    t.run(CHECK, &["源.u", "凭据.u5"], 2);
}
#[test]
fn generated_code_checks_then_releases_matching_receipts() {
    let t = Temp::new(TOY);
    t.derive();
    let expected = t.run(U, &["run", "源.u", "--fold"], 0).0;
    assert_eq!(t.run(U, &["run", "源.u"], 0).0, expected);
    let (got, trace) = t.run(U, &["verify", "源.u", "--evolve", "凭据.u5", "--trace"], 0);
    assert_eq!(got, expected);
    assert!(trace.contains(FORMULA));
    assert!(trace.contains("路径 3 新解 7"));
    t.run(
        U,
        &["build", "源.u", "--evolve", "凭据.u5", "-o", "验证程序"],
        0,
    );
    assert!(t.run("./验证程序", &["--replay"], 0).0.contains("4096 格"));
    assert_eq!(t.run("./验证程序", &[], 0).0, expected);
    t.run(
        U,
        &["build", "源.u", "--evolve", "凭据.u5", "-o", "验证程序"],
        2,
    );
}
#[test]
fn malformed_input_or_ambiguous_options_fail_closed() {
    let t = Temp::new(TOY);
    for opts in [
        "--index present",
        "--rounds 0",
        "--rounds 6",
        "--index off --index auto",
        "--rules absent",
        "--rules",
        "-o",
        "--index",
    ] {
        let mut args = vec!["evolve", "源.u"];
        args.extend(opts.split(' '));
        t.run(U, &args, 2);
    }
    t.derive();
    t.write("行", "错误表头\n1\n");
    let (stdout, _) = t.run(
        U,
        &["verify", "源.u", "--evolve", "凭据.u5", "--input", "行"],
        2,
    );
    assert!(stdout.is_empty());
}
#[test]
fn index_witness_is_optional_and_is_checked_independently() {
    let src = TOY.replace("0..63", "0..511");
    let t = Temp::new(&src);
    t.derive();
    assert!(t.read("凭据.u5").contains("\nlift "));
    let report = t.run(CHECK, &["源.u", "凭据.u5", "--smt"], 0).0;
    assert!(report.contains("weighted-hinge-edit"));
    t.run(U, &["evolve", "源.u", "--index", "off", "-o", "稀疏"], 0);
    assert!(!t.read("稀疏").contains("\nlift "));
    t.write("初值", &"10 5 166 511 0 1 12 0 ".repeat(52));
    let reference = t.run(U, &["run", "源.u", "--fold", "--base", "初值"], 0).0;
    for name in ["稀疏", "凭据.u5"] {
        let (answers, trace) = t.run(
            U,
            &[
                "verify", "源.u", "--evolve", name, "--base", "初值", "--trace",
            ],
            0,
        );
        assert_eq!(answers, reference);
        assert_eq!(trace.contains("路径 1 建索引"), name == "凭据.u5");
    }
}

#[test]
fn try_multiple_checked_routes_when_the_two_winners_disagree() {
    let t = Temp::new(FEE);
    let other = |name: &str, p: u8| {
        let mut out = String::new();
        for l in FEE.lines() {
            if l.starts_with("逐项 ") {
                out +=
                    &format!("逐项 单项(x,k) = (x % 9 + 1) * (k % {p}) + k * x + 若(x == k,7,0)");
            } else if l.starts_with("一体 ") {
                out += &format!("一体 {name}");
            } else {
                out += l
            }
            out.push('\n')
        }
        out
    };
    for (a, n) in [("甲", 5), ("乙", 7), ("丙", 12)] {
        t.write(a, &other(a, n))
    }
    t.run(U, &["forge", "--explore", "甲", "乙", "-o", "规则甲"], 0);
    t.run(U, &["forge", "--explore", "乙", "甲", "-o", "规则乙"], 0);
    assert_eq!(t.read("规则甲"), t.read("规则乙"));
    assert!(t.read("规则甲").contains("-1 -p"));
    let solved = t
        .run(
            U,
            &[
                "evolve",
                "丙",
                "--rules",
                "规则乙",
                "--rounds",
                "1",
                "-o",
                "解",
            ],
            0,
        )
        .0;
    assert!(solved.contains("采用第 1 轮") && !solved.contains("引用规则 0"));
    t.run(CHECK, &["丙", "解"], 0);
    t.run(U, &["forge", "--explore", "甲", "甲", "-o", "重复"], 2);
    t.run(U, &["forge", "--explore", "甲", "-o", "单源"], 2);
    t.run(U, &["forge", "--explore", "甲", "乙", "-o", "规则甲"], 2);
    assert_eq!(t.read("规则甲"), t.read("规则乙"));
}

#[test]
fn missed_targets_improve_the_dictionary_and_recheck_a_third() {
    let t = Temp::new(TOY);
    let other = |n: usize| {
        FEE.lines().map(|l| {
            if l.starts_with("逐项 ") {
                format!("逐项 单项(x,k) = (x % 5 + 2) * (k % {n}) + (x % 7 + 2) * (k % {}) + 最大(x + 1,k) + k * (x + 1)\n",n+1)
            }else{format!("{l}\n")}
        }).collect::<String>()
    };
    for (name, n) in [("甲", 6), ("乙", 8), ("丙", 12)] {
        t.write(name, &other(n));
    }
    let prior = "U5-SEARCH-1\n-1 -1 -p\n";
    t.write("原规则", prior);
    t.run(U, &["revise", "原规则", "甲", "乙", "-o", "新规则"], 0);
    assert_eq!(t.read("原规则"), prior);
    assert!(t.read("新规则").contains("-p -(p+1)"));
    let warm = t
        .run(
            U,
            &[
                "evolve",
                "丙",
                "--rules",
                "新规则",
                "--rounds",
                "1",
                "-o",
                "证",
            ],
            0,
        )
        .0;
    assert!(warm.contains("-12 -13 · 引用规则 2"));
    t.run(CHECK, &["丙", "证"], 0);
    let raw = t.run(U, &["run", "丙", "--fold"], 0).0;
    assert_eq!(raw, t.run(U, &["verify", "丙", "--evolve", "证"], 0).0);
    for args in [
        vec!["revise", "原规则", "甲", "甲", "-o", "空"],
        vec!["revise", "新规则", "甲", "乙", "-o", "空"],
        vec!["revise", "原规则", "乙", "-o", "空"],
        vec!["revise", "原规则", "甲", "乙", "-o", "原规则"],
    ] {
        t.run(U, &args, 2);
    }
    assert_eq!(t.read("原规则"), prior);
    assert!(!t.0.join("空").exists());
}
