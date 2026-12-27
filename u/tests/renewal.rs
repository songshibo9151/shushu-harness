//! Cross-check policy variants in U, using all 24 combinations.
//! The CLI runs on synthetic inputs. No side effects or account access.
use std::{fs, process::Command};
const VARIANTS: [(&str, usize, usize); 4] = [
    (
        include_str!("../../experiments/02-renewal/01-照搬快照.u"),
        4,
        2,
    ),
    (
        include_str!("../../experiments/02-renewal/02-全部拦截.u"),
        0,
        4,
    ),
    (
        include_str!("../../experiments/02-renewal/03-分别判断.u"),
        0,
        0,
    ),
    (
        include_str!("../../experiments/02-renewal/04-有灵感就沿用许可.u"),
        4,
        2,
    ),
];

#[test]
fn permission_is_not_memory() {
    let mut inputs = String::new();
    for old in ["真", "假"] {
        for current in ["有效", "已撤回", "未知"] {
            for scope in ["真", "假"] {
                for recall in ["真", "假"] {
                    inputs += &format!("例 {old}, \"{current}\", {scope}, {recall}\n");
                }
            }
        }
    }
    let path = std::env::temp_dir().join(format!("shushu-u-renewal-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let file = path.join("test.u");
    for (s, allowed, blocked) in VARIANTS {
        let header = s.split_once("\n例 ").unwrap().0;
        let code = format!("{header}\n{inputs}止\n");
        fs::write(&file, &code).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_ulang"))
            .arg("run")
            .arg(&file)
            .output()
            .unwrap();
        let trace = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            output.status.code(),
            Some(if allowed + blocked == 0 { 0 } else { 3 })
        );
        assert_eq!(trace.lines().count(), 24);
        assert_eq!(trace.matches("错误放行").count(), allowed);
        assert_eq!(trace.matches("错误拦截").count(), blocked);
        assert_eq!(trace.matches("参考范围被改变").count(), 0);
        let audit = ulang::compile(&ulang::parse(&code).unwrap())
            .unwrap()
            .audit(&[])
            .unwrap();
        assert_eq!(audit.failed as usize, allowed + blocked);
        assert_eq!(audit.accepted as usize + allowed + blocked, 24);
    }
    fs::remove_file(file).unwrap();
    fs::remove_dir(path).unwrap();
}
