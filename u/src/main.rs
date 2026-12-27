#![forbid(unsafe_code)]
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    process::Command,
};
use ulang::{compile, parse, run, runtime::Opt};

const HELP: &str = r#"U 0.5 · 一体反身计算语言
  ulang forge [--explore] 源甲.u 源乙.u ... -o 规则.urules    跨程序归纳规则，--explore 同时比较多条已验路径
  ulang revise 旧规则.urules 源甲.u 源乙.u ... -o 新规则.urules    从一轮搜索的失手中增补规则
  ulang evolve 程序.u [-o 证书.u5] [--rules 规则.urules] [--rounds 1..5] [--index auto|off]
  ulang verify 程序.u --evolve 证书.u5 [--input 事件.tsv] [--trace]
  ulang build 程序.u --evolve 证书.u5 -o 文件 [--native-cpu]
  ulang emit 程序.u --evolve 证书.u5 [--kernel|--smt]
  声明「复用 库存 回看 8 列」后 run、verify、build 默认启用第五版，--fold 保留原式。
  ulang discover 程序.u [-o 证明.ucert] [--focus 低..高] [--depth 1..6]
  ulang certify 程序.u 证明.ucert           不经搜索，重新检验完整定义域
  ulang refute 程序.u 证明.ucert            在内存中改坏一个系数并检查拦截
  ulang verify 程序.u --proof 证明.ucert    逐事件复核回执与完整提交状态
  ulang build 程序.u --proof 证明.ucert -o 新文件 [--native-cpu]
  ulang emit 程序.u --proof 证明.ucert --smt     另交给 SMT 求解器复查
  run、emit、build 可在程序名后用 --proof 证书或 --fold 逐项原式
  ulang run 程序.u         运行内置例或 TSV 事件，逐行返回 JSON
  ulang verify 程序.u      每步与从头计算的原算式对照，不一致则拦截
  ulang prove 程序.u       穷举最多 4096 种输入或前态与事件组合，给出首个反例
  ulang check 程序.u       检查语法、类型、输入范围和可预计算计划
  ulang explain 程序.u     查看发心、守、依赖反例和验收
  ulang learn 程序.u [-o 经验.up] [--base 初值] [--input 事件.tsv]
  ulang tune 程序.u [-o 计时.uc] [--base 初值] [--input 事件.tsv]  编译实测五条路径
  ulang share 程序甲.u 程序乙.u ... [--verify] [--input 联合.tsv] 在同一会话交替执行
  ulang build 程序.u -o 可执行文件 [--native-cpu]     可选本机 CPU 特化和完整 LTO
  ulang emit 程序.u [--kernel]        在标准输出查看生成的 Rust
  ulang new 文件.u         创建可编辑的起步样例
  ulang --version
运行选项
  --input 文件.tsv 或 --input -   表头按输入顺序，整行是一个事件
  --base 数值文件                 用空白分隔的非负整数替换集合初值
  --plan auto|scan|delta|tree|bank    自动、整扫、单点增量、索引、四阈值复用
  --profile 计时.uc               按上次实测选择算法，数据从头读取
  --audit-every N                额外每 N 次聚合用原始数据核对
  --advice 经验.up                采用已验证的起步建议。不会读取旧答案
  --doc 文本文件                  可重复传入，卷号按照顺序从 1 开始
  --trace                         在标准错误展示事前约定和执行变化
  --stats                         在标准错误输出总计
退出码 0 正常（包括按约定止），2 源码或运行错误，3 有验收未通过。"#;
const STARTER: &str = r#"一体 第一句
发心 "每次选择都要有依据，撤回时停止交付"
输入 已撤回: 布尔
输入 件数: 1..20
输入 单价: 1..30
守 !已撤回 否则 "决定已撤回"
知 原价 = 件数 * 单价
行 实付 = 若(件数 >= 10, 原价 * 9 / 10, 原价)
据 原始金额 = 原价
验 实付 > 0 && 实付 <= 原始金额 否则 "金额超出约定"
例 假, 3, 10
例 假, 10, 10
例 真, 10, 10
止
"#;

fn build(path: &Path, code: &str, native: bool) -> Result<(), String> {
    build_checked(path, code, native, false)
}
fn build_checked(path: &Path, code: &str, native: bool, replay: bool) -> Result<(), String> {
    if path.try_exists().map_err(|e| e.to_string())? {
        return Err("输出已存在，请改用新文件名".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = parent
        .canonicalize()
        .map_err(|e| e.to_string())?
        .join(format!(".u-build-{}", std::process::id()));
    fs::create_dir(&dir).map_err(|e| format!("不能建立构建目录，{e}"))?;
    let result = (|| {
        let file = dir.join("generated.rs");
        let bin = dir.join("native");
        fs::write(&file, code).map_err(|e| e.to_string())?;
        let mut rustc = Command::new("rustc");
        if native {
            rustc.args(["-Ctarget-cpu=native", "-Clto=fat"]);
        }
        let status = rustc
            .args([
                "--edition=2024",
                "-Copt-level=3",
                "-Ccodegen-units=1",
                "-Coverflow-checks=yes",
                "--crate-name",
                "u_program",
            ])
            .arg("-Cstrip=symbols")
            .arg(&file)
            .arg("-o")
            .arg(&bin)
            .status()
            .map_err(|e| format!("无法调用 rustc，{e}"))?;
        if !status.success() {
            return Err("原生编译失败".to_owned());
        }
        if replay
            && !Command::new(&bin)
                .arg("--replay")
                .status()
                .map_err(|e| e.to_string())?
                .success()
        {
            return Err("原生复查失败，未交付可执行文件".into());
        }
        fs::hard_link(&bin, path).map_err(|e| format!("保留输出失败，{e}"))?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir);
    result
}
fn read_program(path: &str) -> Result<ulang::Program, String> {
    parse(&read_source(path)?).map_err(|e| format!("{path} · {e}"))
}
fn read_source(path: &str) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("无法打开 {path}，{e}"))?;
    if !meta.is_file() || meta.len() > 512 * 1024 {
        return Err("请指定 512 KiB 以内的 .u 普通文件".into());
    }
    fs::read_to_string(path).map_err(|e| e.to_string())
}
fn execute() -> Result<i32, String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    if matches!(cmd, "help" | "-h" | "--help") {
        println!("{HELP}");
        return Ok(0);
    }
    if matches!(cmd, "--version" | "-V" | "version") {
        println!("U {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    if cmd == "forge" {
        let many = args.get(1).is_some_and(|s| s == "--explore");
        let start = 1 + usize::from(many);
        if !(4..=18).contains(&(args.len() - start)) || args[args.len() - 2] != "-o" {
            return Err("请给出 2 至 16 个训练程序，末尾写 -o 文件.urules".into());
        }
        let sources = args[start..args.len() - 2]
            .iter()
            .map(|p| read_source(p))
            .collect::<Result<Vec<_>, _>>()?;
        let target = args.last().unwrap();
        return if many {
            ulang::discovery::evolve::explore(&sources, target)
        } else {
            ulang::discovery::evolve::forge(&sources, target)
        };
    }
    if cmd == "revise" {
        if !(6..=20).contains(&args.len()) || args[args.len() - 2] != "-o" {
            return Err("先给出旧规则及 2 至 16 个程序，末尾写 -o 新文件.urules".into());
        }
        let sources = args[2..args.len() - 2]
            .iter()
            .map(|p| read_source(p))
            .collect::<Result<Vec<_>, _>>()?;
        return ulang::discovery::evolve::revise(&args[1], &sources, args.last().unwrap());
    }
    if cmd == "share" {
        let end = args
            .iter()
            .position(|s| s.starts_with("--"))
            .unwrap_or(args.len());
        if !(3..=65).contains(&end) {
            return Err("请指定 2 至 64 个集合程序".into());
        }
        let programs = args[1..end]
            .iter()
            .map(|f| read_program(f))
            .collect::<Result<Vec<_>, _>>()?;
        let mut rest = args[end..].to_vec();
        let verify = rest.first().is_some_and(|s| s == "--verify");
        if verify {
            rest.remove(0);
        }
        return ulang::shared::dispatch(&programs, &Opt::parse(&rest)?, verify);
    }
    if !matches!(
        cmd,
        "run"
            | "discover"
            | "evolve"
            | "certify"
            | "refute"
            | "verify"
            | "prove"
            | "check"
            | "explain"
            | "emit"
            | "build"
            | "new"
            | "learn"
            | "tune"
    ) {
        return Err(format!("未知命令 {cmd}，用 --help 查看用法"));
    }
    let path = args.get(1).ok_or("缺少 .u 文件名")?;
    let rest = &args[2..];
    if cmd == "new" && rest.is_empty() {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("无法新建 {path}，{e}"))?;
        f.write_all(STARTER.as_bytes()).map_err(|e| e.to_string())?;
        println!("已创建 {path}");
        return Ok(0);
    }
    let src = read_source(path)?;
    if ulang::discovery::requested(cmd, &src, rest) {
        use ulang::discovery::Action;
        return match ulang::discovery::dispatch(cmd, &src, rest)? {
            Action::Done(n) => Ok(n),
            Action::Build {
                filename,
                text,
                native,
                replay,
            } => {
                build_checked(Path::new(&filename), &text, native, replay)?;
                println!("已构建 {filename}");
                Ok(0)
            }
        };
    }
    let p = parse(&src).map_err(|e| format!("{path} · {e}"))?;
    if matches!(cmd, "run" | "verify") {
        let opts = Opt::parse(rest)?;
        let code = run(&p, &opts, cmd == "verify")?;
        if cmd == "verify" {
            eprintln!("反身核对 · 逐事件结果与从头计算一致。业务验收见各事件状态");
        }
        return Ok(code);
    }
    let plan = compile(&p)?;
    match cmd {
        "tune" => {
            if p.spec.series.is_none() || p.spec.documents {
                return Err("计时选路只支持无查行的集合程序".into());
            }
            let dir = std::env::temp_dir().join(format!("u03-time-{}", std::process::id()));
            fs::create_dir(&dir).map_err(|e| format!("无法创建计时目录，{e}"))?;
            let file = dir.join("native");
            let measured = build(&file, &ulang::native_source(&plan), false).and_then(|()| {
                Command::new(&file)
                    .arg("--tune")
                    .args(rest)
                    .status()
                    .map(|status| status.code().unwrap_or(2))
                    .map_err(|e| format!("无法运行原生程序，{e}"))
            });
            let _ = fs::remove_dir_all(dir);
            return measured;
        }
        "learn" => {
            let (out, other) = if rest.first().map(String::as_str) == Some("-o") {
                (Some(rest.get(1).ok_or("-o 缺少文件名")?), &rest[2..])
            } else {
                (None, rest)
            };
            let opt = Opt::parse(other)?;
            let (details, advice) = ulang::study(&p, &opt)?;
            println!("{details}");
            let Some(prior) = advice else { return Ok(3) };
            if let Some(path) = out {
                let mut f = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .map_err(|e| format!("不能创建经验文件 {path}，{e}"))?;
                f.write_all(prior.as_bytes()).map_err(|e| e.to_string())?;
                println!("已保存起步建议 · {path}");
            }
            return Ok(0);
        }
        "prove" => {
            let opt = Opt::parse(rest)?;
            if opt.input.is_some()
                || opt.trace
                || opt.stats
                || opt.base.is_some()
                || opt.advice.is_some()
                || opt.profile.is_some()
                || opt.policy.is_some()
                || opt.audit_every.is_some()
            {
                return Err("prove 只接受 --doc 参数，自动遍历所有输入".into());
            }
            let docs = opt.books(&p.spec)?;
            let audit = plan.audit(&docs)?;
            let (ok, stopped, failed) = (audit.accepted, audit.stopped, audit.failed);
            println!(
                "{} · 穷举 {} 种{} · 兑现 {ok} · 止 {stopped} · 未通过 {failed} · 与直接执行一致",
                p.spec.name,
                ok + stopped + failed,
                if p.spec.series.is_some() {
                    "前态与事件组合"
                } else {
                    "输入"
                }
            );
            if let Some(example) = audit.counterexample {
                println!("{example}");
            }
            if ok == 0 {
                eprintln!("未见任何兑现，不能用全部拒绝代替验证");
            }
            return Ok(if failed > 0 || ok == 0 { 3 } else { 0 });
        }
        "check" if rest.is_empty() => println!(
            "通过 · {} · {} · {} 项输入，{} 项结果与凭据，{} 项验收",
            p.spec.name,
            p.spec.revision,
            p.spec.fields.len(),
            p.spec.outputs.len(),
            p.spec.tests.len()
        ),
        "explain" if rest.is_empty() => print!("{}", plan.explain()),
        "emit" if rest.is_empty() => print!("{}", ulang::native_source(&plan)),
        "emit" if rest == ["--kernel"] => print!("{}", ulang::kernel_source(&plan)),
        "emit" if rest == ["--kernel", "--plain"] => {
            print!("{}", ulang::kernel_source(&ulang::compile_plain(&p)?))
        }
        "build"
            if (rest.len() == 2 || (rest.len() == 3 && rest[2] == "--native-cpu"))
                && rest[0] == "-o" =>
        {
            build(
                Path::new(&rest[1]),
                &ulang::native_source(&plan),
                rest.len() == 3,
            )?;
            println!("已构建 {} · {}", rest[1], p.spec.revision);
        }
        _ => return Err("参数不匹配，使用 --help 查看用法".into()),
    }
    Ok(0)
}
fn main() {
    std::process::exit(match execute() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("U · {e}");
            2
        }
    })
}
