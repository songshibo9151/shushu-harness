//! Minimal certificate consumer. No search, compilation or event execution.
#![forbid(unsafe_code)]
use std::{env, fs};

fn read(path: &str, limit: u64) -> Result<String, String> {
    let file = fs::metadata(path).map_err(|e| format!("无法读取 {path}，{e}"))?;
    if !file.is_file() || file.len() > limit {
        return Err(format!("文件大小或类型不符 {path}"));
    }
    fs::read_to_string(path).map_err(|e| e.to_string())
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args == ["--help"] {
        println!("ucheck 程序.u 证书 [--smt | --law 规律 | --law-smt 规律]");
        return Ok(());
    }
    if !(args.len() == 2
        || args.len() == 3 && args[2] == "--smt"
        || args.len() == 4 && matches!(args[2].as_str(), "--law" | "--law-smt"))
    {
        return Err("用法为 ucheck 程序.u 证书 [--smt | --law 规律 | --law-smt 规律]".into());
    }
    let program = read(&args[0], 512 * 1024)?;
    let certificate = read(&args[1], 32 * 1024 * 1024)?;
    let report = if certificate.starts_with("U5-") {
        ulang::discovery::evolve::recheck(&program, &certificate, &args[2..])?
    } else {
        if args.len() > 3 {
            return Err("运行规律需要第五版证书".into());
        }
        ulang::discovery::recheck(&program, &certificate, args.len() == 3)?
    };
    print!("{report}");
    Ok(())
}
fn main() {
    if let Err(err) = run() {
        eprintln!("拒绝 · {err}");
        std::process::exit(2)
    }
}
