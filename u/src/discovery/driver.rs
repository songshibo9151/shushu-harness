use super::{
    Candidate, Checked, Problem, R, RANK, check, code,
    machine::{Formula, Machine},
    search,
};
use crate::{
    Role, plan,
    runtime::{self, Cache, Frame, Opt, ResultV},
};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    time::Instant,
};

pub enum Action {
    Done(i32),
    Build {
        filename: String,
        text: String,
        native: bool,
        replay: bool,
    },
}

// A classic program is never silently routed through the new optimizer.
pub fn requested(cmd: &str, src: &str, rest: &[String]) -> bool {
    matches!(cmd, "evolve" | "discover" | "certify" | "refute")
        || rest
            .first()
            .is_some_and(|a| matches!(a.as_str(), "--evolve" | "--proof" | "--fold"))
        || src.trim_start_matches('\u{feff}').lines().any(|line| {
            line.trim_start()
                .strip_prefix("逐项")
                .or_else(|| line.trim_start().strip_prefix("复用"))
                .is_some_and(|s| s.starts_with(char::is_whitespace))
        })
}
pub(super) struct Live<'a> {
    pub problem: &'a Problem<'a>,
    pub checked: Option<&'a Checked<'a>>,
}
impl Live<'_> {
    fn c(&self) -> &Candidate {
        &self.checked.expect("checked plan required").data
    }
}
impl Formula<RANK> for Live<'_> {
    fn enabled(&self) -> bool {
        self.checked.is_some()
    }
    fn scale(&self) -> i64 {
        self.c().scale
    }
    fn nonnegative_tail(&self) -> bool {
        self.checked.is_some_and(|p| p.nonnegative_tail)
    }
    fn upper_rate(&self, k: u16) -> Option<i64> {
        self.checked?.dual.as_ref().map(|v| v[k as usize])
    }
    fn has_ceiling(&self) -> bool {
        self.checked.is_some_and(|v| v.ceiling.is_some())
    }
    fn support(&self) -> bool {
        self.checked.is_some_and(|v| v.support)
    }
    fn curve(&self) -> Option<u16> {
        self.checked?.curve.then_some((self.problem.nk - 1) as u16)
    }
    fn ceiling(&self, x: u16) -> i64 {
        self.checked.unwrap().ceiling.as_ref().unwrap()[x as usize]
    }
    fn exact(&self) -> bool {
        self.c().exact()
    }
    fn cap_max(&self) -> Option<u16> {
        self.problem
            .term
            .is_none()
            .then_some((self.problem.nx - 1) as u16)
    }
    fn item(&self, x: u16, k: u16) -> ResultV {
        self.problem
            .value(x as usize, k as usize, &mut Cache::new(&[], &[]))
    }
    fn feature(&self, x: u16) -> [i64; RANK] {
        std::array::from_fn(|i| self.c().terms.get(i).map_or(0, |f| f.b[x as usize]))
    }
    fn coeff(&self, k: u16) -> [i64; RANK] {
        std::array::from_fn(|i| self.c().terms.get(i).map_or(0, |f| f.a[k as usize]))
    }
    fn bounds(&self, k: u16) -> [i64; 4] {
        let [l, h] = self.c().residual[k as usize];
        let [u, v] = self.c().unseen[k as usize];
        [l, h, u, v]
    }
}

pub(super) trait Transaction {
    fn propose(&mut self, i: i64, v: i64, max: u16) -> Result<(), crate::runtime::Fault>;
    fn fold(&mut self, k: u16, goal: Option<i64>) -> ResultV;
    fn finish(&mut self, ok: bool);
}
impl Transaction for Machine<Live<'_>, RANK> {
    fn propose(&mut self, i: i64, v: i64, max: u16) -> Result<(), crate::runtime::Fault> {
        self.propose(i, v, max)
    }
    fn fold(&mut self, k: u16, goal: Option<i64>) -> ResultV {
        self.fold(k, goal)
    }
    fn finish(&mut self, ok: bool) {
        self.finish(ok)
    }
}
pub(super) fn event(p: &Problem<'_>, m: &mut impl Transaction, x: &[i64]) -> R<Frame> {
    let r = (|| {
        let mut ctx = Cache::new(&[], &p.program.spec.texts);
        for (i, (guard, _)) in p.program.guards.iter().enumerate() {
            if plan::eval(guard, x, &mut ctx)? == 0 {
                return Ok(Frame {
                    status: -(i as i32) - 1,
                    values: vec![],
                });
            }
        }
        let s = p.program.spec.series.as_ref().unwrap();
        if let Some(w) = s.write
            && x[w.when] != 0
        {
            m.propose(x[w.at], x[w.value], s.max)?
        }
        let mut regs = x.to_vec();
        let mut values = vec![];
        for (idx, b) in p.program.bindings.iter().enumerate() {
            let v = if idx == p.slot {
                m.fold(x[p.param] as u16, p.goal.map(|i| x[i]))?
            } else {
                plan::eval(&b.expr, &regs, &mut ctx)?
            };
            regs.push(v);
            if b.role != Role::Know {
                values.push(v)
            }
        }
        for (i, (e, _)) in p.program.checks.iter().enumerate() {
            if plan::eval(e, &regs, &mut ctx)? == 0 {
                return Ok(Frame {
                    status: i as i32 + 1,
                    values: vec![],
                });
            }
        }
        Ok(Frame { status: 0, values })
    })();
    m.finish(matches!(&r,Ok(row) if row.status==0));
    r
}
fn run(p: &Problem<'_>, checked: Option<&Checked<'_>>, opts: &Opt, verify: bool) -> R<i32> {
    let spec = &p.program.spec;
    let base = spec.series.as_ref().unwrap().load(opts.base.as_deref())?;
    let mut mirror = verify.then(|| {
        Machine::new(
            Live {
                problem: p,
                checked: None,
            },
            base.clone(),
        )
    });
    let mut live = Machine::new(
        Live {
            problem: p,
            checked,
        },
        base,
    );
    let rc = runtime::drive_fold(spec, opts, |row| {
        let r = event(p, &mut live, row);
        if let Some(m) = mirror.as_mut() {
            let original = event(p, m, row);
            if r != original || m.values() != live.values() {
                return Err("优化与逐项原式的回执或提交状态不一致，停止交付".into());
            }
        }
        r
    })?;
    if verify {
        eprintln!("逐事件回执与完整提交状态均匹配逐项原式")
    }
    if opts.stats || opts.trace {
        live.stats.show()
    }
    Ok(rc)
}
pub(super) fn save_new(path: &str, content: &str) -> R<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("仅写入新文件，{path} · {e}"))?;
    if let Err(e) = file
        .write_all(content.as_bytes())
        .and_then(|()| file.sync_all())
    {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e.to_string());
    }
    Ok(())
}
fn read(p: &Problem<'_>, path: &str) -> R<Candidate> {
    let metadata = fs::metadata(path).map_err(|e| format!("无法打开证书，{e}"))?;
    if !metadata.is_file() || metadata.len() > 32 * 1024 * 1024 {
        return Err("请选择小于 32 MiB 的普通证书".into());
    }
    Candidate::decode(p, &fs::read_to_string(path).map_err(|e| e.to_string())?)
}

pub fn dispatch(cmd: &str, src: &str, rest: &[String]) -> R<Action> {
    let p = Problem::parse(src)?;
    if cmd == "evolve"
        || rest.first().is_some_and(|v| v == "--evolve")
        || (p.program.window.is_some()
            && matches!(
                cmd,
                "run" | "verify" | "build" | "emit" | "check" | "explain"
            )
            && !rest
                .first()
                .is_some_and(|v| matches!(v.as_str(), "--fold" | "--proof")))
    {
        return super::evolve::dispatch(cmd, &p, rest);
    }
    if cmd == "discover" {
        let mut opts = search::Options::default();
        let mut out = None;
        let mut r = rest.iter();
        while let Some(flag) = r.next() {
            let val = r.next().ok_or("参数缺少值")?;
            match flag.as_str() {
                "-o" if out.is_none() => out = Some(val),
                "--focus" if opts.focus.is_none() => {
                    let (a, b) = val.split_once("..").ok_or("--focus 应为 低..高")?;
                    opts.focus = Some((
                        a.parse().map_err(|_| "偏好下界错误")?,
                        b.parse().map_err(|_| "偏好上界错误")?,
                    ))
                }
                "--depth" if opts.depth.is_none() => {
                    opts.depth = Some(val.parse().map_err(|_| "特征预算应为整数")?)
                }
                _ => return Err(format!("未知或重复的发现参数 {flag}")),
            }
        }
        let start = Instant::now();
        let (candidate, trace) = search::invent(&p, opts)?;
        let doc = candidate.encode(&p);
        let search_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let checked = check::verify(&p, Candidate::decode(&p, &doc)?)?;
        let check_ms = start.elapsed().as_secs_f64() * 1000.;
        println!(
            "{trace}{}{}搜索和编码 {search_ms:.3} ms · 回读与验证 {check_ms:.3} ms",
            checked.explain(),
            checked.conclusion()
        );
        if let Some(dest) = out {
            save_new(dest, &doc)?;
            println!("证书已写入 {dest}")
        }
        return Ok(Action::Done(0));
    }
    if matches!(cmd, "certify" | "refute") {
        let [file] = rest else {
            return Err("请给出一个 .ucert 证书路径".into());
        };
        let mut c = read(&p, file)?;
        let start = Instant::now();
        if cmd == "refute" {
            // Positive control: reject the original if it was already invalid.
            check::verify(&p, c.clone())?;
            if let Some(t) = c.terms.first_mut() {
                t.a[0] += 1;
            } else {
                c.unseen[0][1] -= 1
            }
            return match check::verify(&p, c) {
                Err(msg) => {
                    println!("原证书通过。仅在内存中篡改候选，已拦截。\n{msg}");
                    Ok(Action::Done(0))
                }
                Ok(_) => Err("故意破坏的候选仍通过，请检查其是否等价".into()),
            };
        }
        let checked = check::verify(&p, c)?;
        println!(
            "{}{}重验 {:.3} ms",
            checked.explain(),
            checked.conclusion(),
            start.elapsed().as_secs_f64() * 1000.
        );
        return Ok(Action::Done(0));
    }
    let (proof, tail) = match rest.first().map(String::as_str) {
        Some("--proof") => {
            let file = rest.get(1).ok_or("--proof 缺少证书")?;
            (Some(check::verify(&p, read(&p, file)?)?), &rest[2..])
        }
        Some("--fold") => (None, &rest[1..]),
        _ => (None, rest),
    };
    match cmd{
        "run"|"verify"=>{
            let opts=Opt::parse(tail)?;
            if cmd=="verify" && proof.is_none(){
                let (proposed,_)=search::invent(&p,Default::default())?;
                let fresh=check::verify(&p,proposed)?;
                return run(&p,Some(&fresh),&opts,true).map(Action::Done)
            }
            run(&p,proof.as_ref(),&opts,cmd=="verify").map(Action::Done)
        }
        "check"|"explain" if tail.is_empty()=>{
            println!("{} · 逐项定义域 {} × {} · {}。未附证书时 run 采用逐项原式。",p.program.spec.name,p.nx,p.nk,
               if p.goal.is_some(){"布尔判断"}else{"精确求和"});
            if let Some(p)=proof{print!("{}{}",p.explain(),p.conclusion())}
            Ok(Action::Done(0))
        }
        "emit" if tail==["--smt"]=>{
            print!("{}",super::smt::export(proof.as_ref().ok_or("--smt 需要 --proof 证书")?));
            Ok(Action::Done(0))
        }
        "emit" if tail.is_empty()||tail==["--kernel"]=>{
            let kernel=code::kernel(&p,proof.as_ref());
            print!("{}",if tail.is_empty(){code::native(&kernel)}else{kernel});
            Ok(Action::Done(0))
        }
        "build" if (tail.len()==2||tail.len()==3 && tail[2]=="--native-cpu")&&tail[0]=="-o"=>{
            let text=code::native(&code::kernel(&p,proof.as_ref()));
            Ok(Action::Build{filename:tail[1].clone(),text,native:tail.len()==3,replay:proof.is_some()})
        }
        _=>Err("逐项程序支持 check、discover、certify、refute、run、verify、build、emit。--proof 证书 紧跟程序路径".into())
    }
}
