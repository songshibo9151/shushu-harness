use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const U: &str = env!("CARGO_BIN_EXE_ulang");
const CHECK: &str = env!("CARGO_BIN_EXE_ucheck");
const CARD: &str = include_str!("../examples/盲题05.u");
const RAW: &str = include_str!("../examples/低秩反例.u");
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);

impl Temp {
    fn new(src: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "U4 自检 {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("源.u"), src).unwrap();
        Self(dir)
    }
    fn run(&self, tool: &str, args: &[&str], code: i32) -> String {
        let output = Command::new(tool)
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        let err = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}: {err}");
        if code == 2 {
            err
        } else {
            String::from_utf8(output.stdout).unwrap()
        }
    }
    fn discover(&self) -> String {
        self.run(U, &["discover", "源.u", "-o", "p"], 0)
    }
    fn build(&self) {
        self.run(U, &["build", "源.u", "--proof", "p", "-o", "应用"], 0);
        assert!(
            self.run("./应用", &["--replay"], 0)
                .contains("原生代码复查通过")
        );
    }
    fn compare(&self, code: i32) -> String {
        let expected = self.run(U, &["run", "源.u", "--fold"], code);
        assert_eq!(
            expected,
            self.run(U, &["run", "源.u", "--proof", "p"], code)
        );
        assert_eq!(
            expected,
            self.run(U, &["verify", "源.u", "--proof", "p"], code)
        );
        assert_eq!(expected, self.run("./应用", &[], code));
        expected
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn stale_or_fabricated_evidence_never_reaches_build() {
    let temp = Temp::new(CARD);
    let trace = temp.discover();
    let report = temp.run(CHECK, &["源.u", "p"], 0);
    assert!(trace.contains(&report) && report.contains("3 阶子式 = -840"));
    let cert = fs::read_to_string(temp.0.join("p")).unwrap();
    let wrong = cert.replacen("\nA 2 4 7 1 1\n", "\nA 3 4 7 1 1\n", 1);
    assert_ne!(wrong, cert);
    fs::write(temp.0.join("bad"), &wrong).unwrap();
    for op in ["build", "verify", "emit", "run"] {
        let mut args = vec![op, "源.u", "--proof", "bad"];
        if op == "build" {
            args.extend(["-o", "不能生成"])
        }
        assert!(temp.run(U, &args, 2).contains("反例 x=0, k=0"));
    }
    assert!(!temp.0.join("不能生成").exists());
    assert!(
        temp.run(CHECK, &["源.u", "bad", "--smt"], 2)
            .contains("反例 x=0, k=0")
    );
    assert!(temp.run(U, &["refute", "源.u", "p"], 0).contains("已拦截"));
    assert_eq!(fs::read_to_string(temp.0.join("p")).unwrap(), cert);
    fs::write(temp.0.join("源.u"), include_str!("../examples/改动一格.u")).unwrap();
    assert!(temp.run(CHECK, &["源.u", "p"], 2).contains("逐字节"));
    assert!(
        temp.run(U, &["discover", "源.u", "-o", "新证书"], 0)
            .contains("4 阶子式 = 304")
    );
    assert!(
        temp.run(U, &["discover", "源.u", "-o", "p"], 2)
            .contains("仅写入新文件")
    );
    assert_eq!(fs::read_to_string(temp.0.join("p")).unwrap(), cert);
}
#[test]
fn zero_rank_and_lazy_undefined_branch_can_be_compiled() {
    let temp = Temp::new(&RAW.replace("最小(x,k)", "若(x==k && 假, 1 / 0, 0)"));
    assert!(temp.discover().contains("0 项因子"));
    temp.build();
    let rows = temp.compare(0);
    assert_eq!(rows.matches("\"总数\":0").count(), 2);
    assert!(temp.run(U, &["refute", "源.u", "p"], 0).contains("已拦截"));
}
#[test]
fn signed_integer_truncation_agrees_with_generated_kernel() {
    let term = "若(x == 0, 0, (0-37) / x) * (k % 3) + (x-9) % 4";
    let temp = Temp::new(
        &RAW.replace("最小(x,k)", term)
            .replace("总数 >= 0", "总数 >= -10000"),
    );
    assert!(temp.discover().contains("恒等式成立"));
    let smt = temp.run(CHECK, &["源.u", "p", "--smt"], 0);
    assert!(smt.contains("(sdiv ") && smt.contains("(srem "));
    assert_eq!(smt.matches("(check-sat)").count(), 23);
    assert_eq!(
        smt,
        temp.run(U, &["emit", "源.u", "--proof", "p", "--smt"], 0)
    );
    temp.build();
    let got = temp.compare(0);
    for k in [2, 4] {
        let want: i64 = [1, 3, 4]
            .iter()
            .map(|&x| (-37_i64 / x) * (k % 3) + (x - 9) % 4)
            .sum();
        assert!(got.contains(&format!("\"总数\":{want}")));
    }
}
#[test]
fn insufficient_exact_budget_and_domain_faults_leave_no_certificate() {
    for (src, needle) in [
        (RAW.to_owned(), "不交付近似"),
        (
            RAW.replace("最小(x,k)", "若(k==11, 9/(x-9), 1)"),
            "x=9, k=11",
        ),
    ] {
        let temp = Temp::new(&src);
        assert!(
            temp.run(U, &["discover", "源.u", "-o", "p"], 2)
                .contains(needle)
        );
        assert!(!temp.0.join("p").exists());
        // The fault is outside the two built-in examples.
        assert_eq!(temp.run(U, &["run", "源.u"], 0).lines().count(), 2);
    }
}
#[test]
fn alternative_focus_is_not_a_runtime_restriction() {
    let text = include_str!("../examples/保障判断.u")
        .replace("0..4095", "0..31")
        .replace("0..4096", "0..32")
        .replace("5, 20, 2", "31, 26, 2");
    let temp = Temp::new(&text);
    for (arg, val) in [
        ("--depth", "7"),
        ("--depth", "0"),
        ("--focus", "31..33"),
        ("--focus", "4..2"),
    ] {
        temp.run(U, &["discover", "源.u", arg, val, "-o", "p"], 2);
        assert!(!temp.0.join("p").exists());
    }
    let trace = temp.run(
        U,
        &[
            "discover", "源.u", "--focus", "1..4", "--depth", "2", "-o", "p",
        ],
        0,
    );
    assert!(trace.contains("残差区间成立") && trace.contains("32 × 33 = 1056"));
    temp.build();
    let rows = temp.compare(0);
    assert!(rows.lines().nth(1).unwrap().contains("\"可以供应\":true"));
}
#[test]
fn failed_proposal_withdrawal_and_guard_are_observable_and_atomic() {
    let temp = Temp::new(include_str!("../examples/承诺与回退.u"));
    temp.discover();
    temp.build();
    let result = temp.compare(3);
    let lines: Vec<_> = result.lines().collect();
    assert_eq!(lines.len(), 7);
    for (i, cost) in [(0, 27), (2, 27), (4, 38), (6, 38)] {
        assert!(lines[i].contains(&format!("\"费用\":{cost}")));
    }
    for i in [1, 3, 5] {
        assert!(!lines[i].contains("\"行\"") && !lines[i].contains("\"据\""));
    }
}
