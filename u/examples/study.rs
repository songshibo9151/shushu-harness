//! Recreate the bounded transfer experiment from source, using fresh files.
//! cargo build --locked -p ulang --bins --release
//! cargo run --locked -p ulang --release --example study
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
const TRAINING: &[usize] = &[5, 7];
const PERIODS: &[usize] = &[3, 4, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 19];
const FAMILIES: [&str; 8] = [
    "周期价",
    "边界奖",
    "正反班",
    "轮转系数",
    "跨区价",
    "双段班",
    "轮值奖",
    "双周期",
];

fn generate(family: usize, p: usize) -> String {
    let (a, b, c, n) = (p % 5 + 2, p % 9 + 1, p % 3 + 2, p + 1);
    let expressions = [
        format!(
            "(x % 11 + 1) * (k * k + 1) + (x % 7 + 2) * (k % {p}) + (最大(x,k) - 最小(x,k)) * (x % 3 + 1) + x * k"
        ),
        format!("(x % 9 + 1) * (k % {p}) + k * x + 若(x == k,7,0)"),
        format!("(x % 8 + 1) * 若((k / {p}) % 2 == 0,1,0) + k * x + 最小(x + 3,k) * (x % 4 + 2)"),
        format!("(x % 5 + 1) * (k % {p}) * k + 若(x == k,23,0) + x * (k + 1)"),
        format!(
            "(x % 13 + {a}) * (k * k + 2 * k + 3) + (x % 4 + 1) * ((k + {b}) % {p}) + (x % 3 + 4) * 最大(x + {c},k)"
        ),
        format!(
            "若((k / {p}) % 2 == 1,x % 9 + {a}, 2) + 最小(x + {b},k) * {c} + 最大(x,k + 3) * {a} + x * k"
        ),
        format!(
            "(x % 7 + {c}) * ((k + {a}) % {p}) * (k + {b}) + 若(x + {a} == k, x + {c}, 0) + 2 * x * k"
        ),
        format!(
            "(x % 5 + {c}) * ((k + {a}) % {p}) + (x % 7 + {b}) * (k % {n}) + 最大(x + 1,k) + k * (x + {a})"
        ),
    ];
    let mut s = String::new();
    for line in include_str!("轮值结算.u").lines() {
        if line.starts_with("一体 ") {
            s += &format!("一体 {}{p:02}", FAMILIES[family]);
        } else if line.starts_with("逐项 ") {
            s += &format!("逐项 单项(x,k) = {}", expressions[family]);
        } else {
            s += line;
        }
        s.push('\n');
    }
    s
}

struct Lab {
    dir: PathBuf,
    bin: PathBuf,
}
impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
impl Lab {
    fn new() -> Self {
        let exe = std::env::current_exe().unwrap();
        let bin = exe.parent().and_then(Path::parent).unwrap().to_path_buf();
        let dir = std::env::temp_dir().join(format!("u-study-{}", std::process::id()));
        fs::create_dir(&dir).expect("create fresh study directory");
        Self { dir, bin }
    }
    fn exec(&self, cmd: &str, args: &[&str]) -> Vec<u8> {
        let result = Command::new(
            self.bin
                .join(format!("{cmd}{}", std::env::consts::EXE_SUFFIX)),
        )
        .args(args)
        .current_dir(&self.dir)
        .output()
        .expect("build the U binaries first");
        assert!(
            result.status.success(),
            "{cmd} {args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        result.stdout
    }
    fn prepare(&self, i: usize, p: usize) -> String {
        let name = format!("{}-{p}.u", FAMILIES[i]);
        fs::write(self.dir.join(&name), generate(i, p)).unwrap();
        name
    }
    fn probe(&self, src: &str, rule: &str) -> bool {
        let certificate = format!("{src}.{rule}.u5");
        let stdout = self.exec(
            "ulang",
            &[
                "evolve",
                src,
                "--rounds",
                "1",
                "--rules",
                rule,
                "-o",
                &certificate,
            ],
        );
        self.exec("ucheck", &[src, &certificate]);
        let fast = self.exec("ulang", &["verify", src, "--evolve", &certificate]);
        let reference = self.exec("ulang", &["run", src, "--fold"]);
        assert_eq!(fast, reference, "receipt mismatch in {src}");
        String::from_utf8(stdout).unwrap().contains("采用第 1 轮")
    }
}

fn main() {
    let lab = Lab::new();
    let mut files = Vec::new();
    for family in 0..4 {
        for &p in TRAINING {
            files.push(lab.prepare(family, p));
        }
    }
    let mut forge = vec!["forge", "--explore"];
    forge.extend(files.iter().map(String::as_str));
    forge.extend(["-o", "before"]);
    lab.exec("ulang", &forge);
    let a = lab.prepare(7, 6);
    let b = lab.prepare(7, 8);
    lab.exec("ulang", &["revise", "before", &a, &b, "-o", "after"]);
    let mut total = [0_usize; 3];
    let mut before = [0_usize; 3];
    let mut after = [0_usize; 3];
    let mut lost = 0;
    println!("program,split,before,after");
    for family in 0..8 {
        for &p in PERIODS {
            let split = if p > 16 {
                2
            } else if family == 7 && (p == 6 || p == 8) {
                1
            } else {
                0
            };
            let src = lab.prepare(family, p);
            let old = lab.probe(&src, "before");
            let new = lab.probe(&src, "after");
            total[split] += 1;
            before[split] += usize::from(old);
            after[split] += usize::from(new);
            lost += usize::from(old && !new);
            println!(
                "{src},{},{},{}",
                ["held-out", "feedback", "edge"][split],
                u8::from(old),
                u8::from(new)
            );
        }
    }
    eprintln!("before {before:?} after {after:?} total {total:?} lost {lost}");
    assert_eq!(total, [94, 2, 16]);
    assert_eq!((before, after, lost), ([88, 0, 0], [92, 2, 0], 0));
}
