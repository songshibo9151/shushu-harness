//! Fifth-generation U. Search compression, finite-domain reconstruction
//! and certified runtime specialization are separate obligations.
use super::{Action, Grid, Problem, R, code, driver, machine::Machine, runtime};
use engine::{Basis, Engine, Formula};
use proof::{Checked, Proof};
use search::{Grammar, Route};
use std::{fmt::Write, fs, time::Instant};

mod bounds;
mod emit;
mod engine;
mod index;
mod index_proof;
mod law;
mod lift;
mod proof;
mod reduce;
mod search;
mod smt;
#[cfg(test)]
mod tests;

fn read(path: &str, limit: u64) -> R<String> {
    let info = fs::metadata(path).map_err(|e| format!("无法读取 {path}，{e}"))?;
    if !info.is_file() || info.len() > limit {
        return Err(format!("文件 {path} 超过长度限制或类型不符"));
    }
    fs::read_to_string(path).map_err(|e| e.to_string())
}
fn propose(g: &Grid, poly: &[i64], cap: bool) -> Option<Proof> {
    let mut offsets = vec![0];
    let mut cells = vec![];
    let sparse_limit = (g.nx / 6).clamp(2, 64);
    let parts: Vec<_> = poly
        .iter()
        .copied()
        .enumerate()
        .filter(|v| v.1 != 0)
        .collect();
    for k in 0..g.nk {
        if poly.len() > 1 && k + 1 >= poly.len() {
            let first = cells.len();
            for x in 0..g.nx {
                let y = parts.iter().map(|&(d, c)| c * g.f(x, k - d)).sum::<i64>();
                if y != 0 {
                    if cells.len() - first >= sparse_limit || cells.len() >= proof::CELLS {
                        return None;
                    }
                    cells.push((x as u16, y));
                }
            }
        }
        offsets.push(cells.len() as u32)
    }
    Some(Proof {
        poly: poly.to_vec(),
        lift: None,
        offsets,
        cells,
        cap,
    })
}
struct Found {
    proof: Checked,
    log: String,
    route: Route,
}
fn discover(p: &Problem<'_>, grammar: &Grammar, rounds: usize) -> R<Found> {
    plan_for(p, grammar, rounds, true)
}
fn plan_for(p: &Problem<'_>, grammar: &Grammar, rounds: usize, index: bool) -> R<Found> {
    let g = Grid::build(p)?;
    let cap =
        p.term.is_none() || (0..p.nk).all(|k| (0..p.nx).all(|x| g.f(x, k) == x.min(k) as i64));
    let s = search::search(&g, grammar, rounds)?;
    let mut log = s.log;
    let mut route = vec![];
    let mut proposed = None;
    // A sample influences cost only. A dense column rejects this lowering.
    let mut rejected = 0;
    for trial in s.results.iter().take(8) {
        if let Some(proof) = propose(&g, &trial.mask, cap) {
            route = trial.steps.clone();
            writeln!(
                log,
                "采用第 {} 轮 {} · 引用规则 {} · 绝不读取未来事件",
                trial.round,
                search::notation(&route),
                trial.rule
            )
            .unwrap();
            proposed = Some(proof);
            break;
        }
        rejected += 1;
    }
    let mut proposal = proposed.unwrap_or_else(|| propose(&g, &[1], cap).unwrap());
    writeln!(log, "搜索合计 {} 种 · 密集候选退回 {rejected}", s.tried).unwrap();
    if index {
        proposal.lift = lift::infer(p, &g, &proposal);
    } else {
        log.push_str("对照实验 · 已禁用前缀索引推导\n")
    }
    let doc = proposal.encode(p);
    let proof = proof::check(p, &doc)?;
    Ok(Found { proof, log, route })
}
fn alternatives(p: &Problem<'_>) -> R<Vec<(Route, usize)>> {
    let grid = Grid::build(p)?;
    let cap = p.term.is_none()
        || (0..grid.nk).all(|k| (0..grid.nx).all(|x| grid.f(x, k) == x.min(k) as i64));
    let search = search::search(&grid, &Grammar::default(), 5)?;
    let budget = (2_000_000 / (grid.nx * grid.nk)).clamp(3, 10);
    let mut routes = Vec::new();
    let first = search
        .results
        .iter()
        .take(32)
        .find(|trial| trial.steps.len() >= 2 && propose(&grid, &trial.mask, cap).is_some());
    let Some(first) = first else {
        return Ok(routes);
    };
    let moves = search::neighbours(&grid, &first.steps, &search.results);
    for row in moves.into_iter().take(96) {
        if routes.len() == budget {
            break;
        }
        let Some(mask) = search::expand(&row) else {
            continue;
        };
        if let Some(plan) = propose(&grid, &mask, cap) {
            let checked = proof::check(p, &plan.encode(p))?;
            routes.push((row, checked.proof.cells.len()))
        }
    }
    Ok(routes)
}
pub fn explore(sources: &[String], dest: &str) -> R<i32> {
    train(sources, dest, true)
}
pub fn forge(sources: &[String], dest: &str) -> R<i32> {
    train(sources, dest, false)
}
fn train(sources: &[String], dest: &str, explore: bool) -> R<i32> {
    if !(2..=16).contains(&sources.len()) {
        return Err("需要两到十六份不同的源程序".into());
    }
    let mut groups = vec![];
    let mut routes = vec![];
    for (i, src) in sources.iter().enumerate() {
        if sources[..i].contains(src) {
            return Err("重复的训练源程序".into());
        }
        let p = Problem::parse(src)?;
        if explore {
            let rows = alternatives(&p)?;
            let mut group = vec![];
            for (steps, count) in rows {
                println!(
                    "训练 {} · {} · 校正 {} 项",
                    p.program.spec.name,
                    search::notation(&steps),
                    count
                );
                group.push(steps)
            }
            groups.push(group);
            continue;
        }
        let found = discover(&p, &Grammar::default(), 5)?;
        println!(
            "训练 {} · {} · 校正 {} 项",
            p.program.spec.name,
            search::notation(&found.route),
            found.proof.proof.cells.len()
        );
        if found.route.len() >= 2 {
            routes.push(found.route)
        }
    }
    let grammar = if explore {
        Grammar::portfolio(&groups)?
    } else {
        Grammar::infer(&routes)?
    };
    let doc = grammar.encode();
    Grammar::decode(&doc)?;
    driver::save_new(dest, &doc)?;
    print!(
        "归纳 {} 条搜索规则，p 为尚未绑定的移位，目标程序仍须全域复验。\n{doc}",
        grammar.0.len()
    );
    Ok(0)
}
// Process training tasks in order. Only a miss can trigger deeper search.
// Both original missed programs must be recovered in one round by the
// proposed grammar before it can influence any later task.
pub fn revise(prior: &str, sources: &[String], dest: &str) -> R<i32> {
    if !(2..=16).contains(&sources.len()) {
        return Err("增补需要 2 至 16 个不同的程序".into());
    }
    let mut grammar = Grammar::decode(&read(prior, 4096)?)?;
    let initial = grammar.0.len();
    let mut misses: Vec<(usize, Route)> = vec![];
    for (i, src) in sources.iter().enumerate() {
        if sources[..i].contains(src) {
            return Err("重复的训练源程序".into());
        }
        let p = Problem::parse(src)?;
        let name = &p.program.spec.name;
        let first = plan_for(&p, &grammar, 1, false)?;
        if !first.route.is_empty() {
            println!("一轮命中 {name} · {}", search::notation(&first.route));
            continue;
        }
        let deeper = plan_for(&p, &Grammar::default(), 4, false)?;
        if deeper.route.len() < 2 {
            println!("未找到可用路径 {name} · 保留原式");
            continue;
        }
        println!("一轮未中 {name} · 深搜 {}", search::notation(&deeper.route));
        let mut indexed = None;
        for (j, (source, route)) in misses.iter().enumerate() {
            let Some(next) = grammar.extend_from(route, &deeper.route) else {
                continue;
            };
            let candidate = Grammar::decode(&next.encode())?;
            let prev = Problem::parse(&sources[*source])?;
            if !plan_for(&prev, &candidate, 1, false)?.route.is_empty()
                && !plan_for(&p, &candidate, 1, false)?.route.is_empty()
            {
                println!(
                    "增补第 {} 条 · {} · {} 与 {name} 一轮全域复验通过",
                    next.0.len(),
                    search::notation(next.0.last().unwrap()),
                    prev.program.spec.name
                );
                grammar = candidate;
                indexed = Some(j);
                break;
            }
        }
        if let Some(j) = indexed {
            misses.remove(j);
        } else {
            misses.push((i, deeper.route))
        }
    }
    if grammar.0.len() == initial {
        return Err("没有通过双程序复验的新规则，或规则库已满。原规则保持不变。".into());
    }
    let doc = grammar.encode();
    driver::save_new(dest, &doc)?;
    println!(
        "已保留 {initial} 条，新增 {} 条，所有新程序仍须独立复验。",
        grammar.0.len() - initial
    );
    Ok(0)
}
pub fn recheck(source: &str, doc: &str, kind: &[String]) -> R<String> {
    let p = Problem::parse(source)?;
    let c = proof::check(&p, doc)?;
    match kind {
        [] => Ok(c.describe(&p)),
        [mode] if mode == "--smt" => Ok(smt::export(&c)),
        [mode, line] if mode == "--law" || mode == "--law-smt" => {
            let law = law::Law::parse(line, &c.proof.poly, p.nk, proof::window(&p))?;
            if mode == "--law-smt" {
                return Ok(smt::instance(&c, &law));
            }
            Ok(format!(
                "规律恒等式通过 · {}\n{}\n仅限有足够历史列且校正在界内的平移。A 为当前集合的总值，R 为校正。历史列先按已提交的改动修补。\n",
                law.encode(),
                law.explain()
            ))
        }
        _ => Err("第五版可用 --smt、--law 或 --law-smt 加一条 L5 规律".into()),
    }
}

struct Interpreted<'a> {
    p: &'a Problem<'a>,
    cert: &'a Checked,
}
impl Formula for Interpreted<'_> {
    fn basis(&self) -> Basis<'_> {
        let q = &self.cert.proof;
        Basis {
            nx: self.p.nx,
            nk: self.p.nk,
            window: proof::window(self.p),
            cap: q.cap,
            poly: &q.poly,
            offsets: &q.offsets,
            cells: &q.cells,
            lift: q.lift.as_ref().map(index_proof::Lift::layout),
        }
    }
    fn item(&self, x: u16, k: u16) -> i64 {
        self.p
            .value(x as usize, k as usize, &mut runtime::Cache::new(&[], &[]))
            .expect("finite grid checked")
    }
}
impl driver::Transaction for Engine<Interpreted<'_>> {
    fn propose(&mut self, i: i64, v: i64, max: u16) -> Result<(), runtime::Fault> {
        self.propose(i, v, max)
    }
    fn fold(&mut self, k: u16, goal: Option<i64>) -> runtime::ResultV {
        self.fold(k, goal)
    }
    fn finish(&mut self, ok: bool) {
        self.finish(ok)
    }
}
fn run(p: &Problem<'_>, cert: &Checked, opt: &runtime::Opt, verify: bool) -> R<i32> {
    let spec = &p.program.spec;
    let base = spec.series.as_ref().unwrap().load(opt.base.as_deref())?;
    let mut mirror = verify.then(|| {
        Machine::new(
            driver::Live {
                problem: p,
                checked: None,
            },
            base.clone(),
        )
    });
    let mut state = Engine::new(Interpreted { p, cert }, base);
    let mut seq = 0;
    let res = runtime::drive_fold(spec, opt, |row| {
        seq += 1;
        let frame = driver::event(p, &mut state, row);
        if let Some(m) = mirror.as_mut() {
            let raw = driver::event(p, m, row);
            if raw != frame || m.values() != state.values() {
                return Err(format!("第 {seq} 笔校验失败，停止交付"));
            }
        }
        if opt.trace {
            eprintln!("{}", state.trace(seq))
        }
        frame
    })?;
    if verify {
        eprintln!("第五版 · 逐项原式、逐笔回执和提交状态一致 · {seq} 笔")
    }
    if opt.trace || opt.stats {
        state.stats.show()
    }
    Ok(res)
}
pub(super) fn dispatch(cmd: &str, p: &Problem<'_>, args: &[String]) -> R<Action> {
    if cmd == "evolve" {
        let mut grammar = None;
        let mut out = None;
        let mut rounds = None;
        let mut index = None;
        for pair in args.chunks(2) {
            let [flag, value] = pair else {
                return Err("发现参数缺少值".into());
            };
            match flag.as_str() {
                "-o" if out.is_none() => out = Some(value),
                "--rules" if grammar.is_none() => {
                    grammar = Some(Grammar::decode(&read(value, 4096)?)?)
                }
                "--index" if index.is_none() => {
                    index = Some(match value.as_str() {
                        "auto" => true,
                        "off" => false,
                        _ => return Err("索引选项为 auto 或 off".into()),
                    })
                }
                "--rounds" if rounds.is_none() => {
                    rounds = Some(value.parse::<usize>().map_err(|_| "搜索轮数应为整数")?)
                }
                _ => return Err(format!("未知或重复的参数 {flag}")),
            }
        }
        let start = Instant::now();
        let found = plan_for(
            p,
            &grammar.unwrap_or_default(),
            rounds.unwrap_or(4),
            index.unwrap_or(true),
        )?;
        print!("{}{}", found.log, found.proof.describe(p));
        println!("推导和重验 {:.3} ms", start.elapsed().as_secs_f64() * 1000.);
        if let Some(path) = out {
            driver::save_new(path, &found.proof.proof.encode(p))?;
        }
        return Ok(Action::Done(0));
    }
    let (proof, args) = if args.first().is_some_and(|v| v == "--evolve") {
        let file = args.get(1).ok_or("--evolve 缺少证书路径")?;
        (proof::check(p, &read(file, 32 << 20)?)?, &args[2..])
    } else {
        (discover(p, &Grammar::default(), 4)?.proof, args)
    };
    match cmd {
        "check" | "explain" if args.is_empty() => {
            print!("{}", proof.describe(p));
            Ok(Action::Done(0))
        }
        "run" | "verify" => Ok(Action::Done(run(
            p,
            &proof,
            &runtime::Opt::parse(args)?,
            cmd == "verify",
        )?)),
        "emit" if args == ["--smt"] => {
            print!("{}", smt::export(&proof));
            Ok(Action::Done(0))
        }
        "emit" if args.is_empty() || args == ["--kernel"] => {
            let k = emit::kernel(p, &proof);
            print!(
                "{}",
                if args.is_empty() {
                    code::render_native(&k, true)
                } else {
                    k
                }
            );
            Ok(Action::Done(0))
        }
        "build"
            if (args.len() == 2 || args.len() == 3 && args[2] == "--native-cpu")
                && args[0] == "-o" =>
        {
            Ok(Action::Build {
                filename: args[1].clone(),
                text: code::render_native(&emit::kernel(p, &proof), true),
                native: args.len() == 3,
                replay: true,
            })
        }
        _ => Err("用法见 ./u --help，--evolve 证书 须紧跟程序名".into()),
    }
}
