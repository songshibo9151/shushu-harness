use super::runtime::*;
use super::{Expr, Metric, Node, Op, Program, Role};
use std::fmt::Write as _;

const MAX_STATES: usize = 4096;
const MAX_CELLS: usize = 32768;
const WORK_BUDGET: usize = 6_000_000;
#[derive(Debug, Clone)]
pub(crate) struct Key {
    pub input: usize,
    pub size: usize,
    pub stride: usize,
}
#[derive(Debug)]
pub(crate) struct Table {
    pub keys: Vec<Key>,
    pub values: Vec<i64>,
    pub states: usize,
    pub examples: Vec<String>,
    pub removed: Vec<String>,
}
#[derive(Debug)]
pub(crate) enum Plan {
    Direct(&'static str),
    Lookup(Table),
}
pub struct Engine<'a> {
    pub(crate) program: &'a Program,
    pub(crate) proof: crate::algebra::Proof,
    pub(crate) plans: Vec<Plan>,
}

/// Only synthetic rows from the declared domain are eligible for a witness.
/// Runtime events and refused values are never used as examples here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Audit {
    pub accepted: usize,
    pub stopped: usize,
    pub failed: usize,
    pub counterexample: Option<String>,
}

pub(crate) fn eval(e: &Expr, regs: &[i64], ctx: &mut Cache<'_>) -> ResultV {
    use Op::*;
    match &e.kind {
        Node::Lit(n) => Ok(*n),
        Node::Enough(key, goal) => Ok(i64::from(
            ctx.pool
                .as_mut()
                .ok_or("未绑定集合")?
                .covers(key.get(regs), regs[*goal]),
        )),
        Node::Measure(m, j) => {
            let f = ctx.pool.as_ref().ok_or("未绑定集合")?.facts[*j];
            Ok(match m {
                Metric::Total => f.total,
                Metric::Size => f.len,
                Metric::Capped => f.capped,
                Metric::Reached => f.reached,
                Metric::Below => f.len - f.reached,
                Metric::Excess => f.total - f.capped,
            })
        }
        Node::Ref(i) => Ok(regs[*i]),
        Node::Apply(op, a) => {
            let x = eval(&a[0], regs, ctx)?;
            match op {
                Not => return Ok(i64::from(x == 0)),
                Neg => return neg(x),
                If => return eval(&a[if x != 0 { 1 } else { 2 }], regs, ctx),
                And if x == 0 => return Ok(0),
                Or if x != 0 => return Ok(1),
                Count => return ctx.count(x),
                _ => {}
            }
            let y = eval(&a[1], regs, ctx)?;
            match op {
                Add => add(x, y),
                Sub => sub(x, y),
                Mul => mul(x, y),
                Div => div(x, y),
                Rem => rem(x, y),
                Min => Ok(x.min(y)),
                Max => Ok(x.max(y)),
                And | Or => Ok(y),
                Eq => Ok((x == y) as i64),
                Ne => Ok((x != y) as i64),
                Lt => Ok((x < y) as i64),
                Le => Ok((x <= y) as i64),
                Gt => Ok((x > y) as i64),
                Ge => Ok((x >= y) as i64),
                Query => ctx.query(x, y),
                _ => unreachable!(),
            }
        }
    }
}
impl Domain {
    pub(crate) fn size(&self) -> Option<usize> {
        match self {
            Self::Bool => Some(2),
            Self::Text(t) => Some(t.len()),
            Self::Num(lo, hi) => usize::try_from(i128::from(*hi) - i128::from(*lo) + 1).ok(),
        }
    }
    fn at(&self, i: usize) -> i64 {
        match self {
            Self::Bool => i as i64,
            Self::Text(t) => t[i],
            Self::Num(lo, _) => lo + i as i64,
        }
    }
    fn index(&self, v: i64) -> usize {
        match self {
            Self::Bool => v as usize,
            Self::Text(t) => t.iter().position(|&x| x == v).expect("validated input"),
            Self::Num(lo, _) => (v - lo) as usize,
        }
    }
}
impl Table {
    fn index(&self, fields: &[Field], data: &[i64]) -> usize {
        self.keys.iter().fold(0, |n, k| {
            n * k.size + fields[k.input].domain.index(data[k.input])
        })
    }
    fn value(&self, fields: &[Field], data: &[i64]) -> i64 {
        self.values[self.index(fields, data)]
    }
}

fn mark(e: &Expr, needed: &mut [bool], work: &mut usize) -> bool {
    *work += 1;
    match &e.kind {
        Node::Ref(i) => {
            needed[*i] = true;
            true
        }
        Node::Apply(op, args) => {
            !matches!(op, Op::Query | Op::Count) && args.iter().all(|a| mark(a, needed, work))
        }
        Node::Lit(_) => true,
        Node::Measure(..) | Node::Enough(..) => false,
    }
}
fn assign(keys: &[Key], fields: &[Field], regs: &mut [i64], i: usize) {
    for k in keys {
        regs[k.input] = fields[k.input].domain.at((i / k.stride) % k.size);
    }
}
fn show(s: &Spec, ty: Ty, v: i64) -> String {
    match ty {
        Ty::Text => quote(&s.texts[v as usize]),
        Ty::Bool => (if v == 0 { "假" } else { "真" }).into(),
        _ => v.to_string(),
    }
}
fn row_signature(keys: &[Key], s: &Spec, i: usize) -> String {
    keys.iter()
        .map(|k| {
            let field = &s.fields[k.input];
            format!(
                "{}={}",
                field.name,
                show(
                    s,
                    field.domain.ty(),
                    field.domain.at((i / k.stride) % k.size)
                )
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn learn(p: &Program, b: usize, budget: &mut usize, cells: &mut usize) -> Result<Plan, String> {
    let end = &p.bindings[b];
    if end.role != Role::Know {
        return Ok(Plan::Direct(if end.expr.ty == Ty::Lines {
            "按文稿和检索词复用，边界失效即清除"
        } else {
            "使用本次事件值"
        }));
    }
    let fields = &p.spec.fields;
    let n = fields.len();
    let mut needed = vec![false; n + b + 1];
    needed[n + b] = true;
    let mut work = 0;
    let mut todo = Vec::new();
    for j in (0..=b).rev() {
        if needed[n + j] {
            if !mark(&p.bindings[j].expr, &mut needed, &mut work) {
                return Ok(Plan::Direct("依赖运行时材料"));
            }
            todo.push(j);
        }
    }
    todo.reverse();
    let mut all = Vec::new();
    let mut states = 1;
    for (i, f) in fields.iter().enumerate().rev() {
        if !needed[i] {
            continue;
        }
        let Some(size) = f.domain.size().filter(|x| *x <= MAX_STATES / states) else {
            return Ok(Plan::Direct("输入范围较大，保留原算式"));
        };
        all.push(Key {
            input: i,
            size,
            stride: states,
        });
        states *= size;
    }
    all.reverse();
    let cost = states * (work + all.len() * 3 + 2);
    if cost > *budget || states + *cells > MAX_CELLS {
        return Ok(Plan::Direct("达到预计算预算"));
    }
    *budget -= cost;
    let mut truth = Vec::with_capacity(states);
    let mut reg = vec![0; n + b + 1];
    let mut ctx = Cache::new(&[], &p.spec.texts);
    for i in 0..states {
        assign(&all, fields, &mut reg, i);
        for &j in &todo {
            match eval(&p.bindings[j].expr, &reg, &mut ctx) {
                Ok(v) => reg[n + j] = v,
                Err(_) => return Ok(Plan::Direct("存在可能失败的输入，保留短路与报错顺序")),
            }
        }
        truth.push(reg[n + b]);
    }
    // A coordinate is indispensable if changing just that coordinate can change
    // the result. Enumerate each fibre against its first element. The domain
    // here is the full Cartesian product, before any run-time guard.
    let mut examples = Vec::new();
    let mut keys = Vec::new();
    let mut removed = Vec::new();
    for k in &all {
        let witness = (0..states).find_map(|i| {
            let other = i - ((i / k.stride) % k.size) * k.stride;
            (truth[i] != truth[other]).then_some((other, i))
        });
        if let Some((a, d)) = witness {
            examples.push(format!(
                "保留 {}，若忽略它会混同 [{}] → {} 和 [{}] → {}",
                fields[k.input].name,
                row_signature(&all, &p.spec, a),
                show(&p.spec, end.expr.ty, truth[a]),
                row_signature(&all, &p.spec, d),
                show(&p.spec, end.expr.ty, truth[d])
            ));
            keys.push(k.clone());
        } else {
            removed.push(fields[k.input].name.clone());
        }
    }
    let count: usize = keys.iter().map(|k| k.size).product();
    let mut t = Table {
        keys,
        values: vec![0; count],
        examples,
        removed,
        states,
    };
    for (i, &v) in truth.iter().enumerate() {
        assign(&all, fields, &mut reg, i);
        let ix = t.index(fields, &reg);
        t.values[ix] = v;
    }
    for (i, &v) in truth.iter().enumerate() {
        assign(&all, fields, &mut reg, i);
        if t.value(fields, &reg) != v {
            return Err(format!("第 {} 行，压缩后的表与原算式不符，停止", end.line));
        }
    }
    *cells += count;
    Ok(Plan::Lookup(t))
}

pub fn compile(p: &Program) -> Result<Engine<'_>, String> {
    compile_inner(p, true)
}
/// Retain the old algebra for audits and the ablation benchmark.
pub fn compile_plain(p: &Program) -> Result<Engine<'_>, String> {
    compile_inner(p, false)
}
fn compile_inner(program: &Program, optimize: bool) -> Result<Engine<'_>, String> {
    let proof = if optimize {
        crate::algebra::analyze(program)
    } else {
        Default::default()
    };
    let p = proof.lowered.as_ref().unwrap_or(program);
    let mut budget = WORK_BUDGET;
    let mut cells = 0;
    let plans = (0..p.bindings.len())
        .map(|b| learn(p, b, &mut budget, &mut cells))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Engine {
        program,
        proof,
        plans,
    })
}

impl Engine<'_> {
    pub(crate) fn optimized(&self) -> &Program {
        self.proof.lowered.as_ref().unwrap_or(self.program)
    }
    /// Finite, single-event extensional check. Do not call it a proof about
    /// undeclared inputs, multiple identities or the world outside this run.
    pub fn exhaustive(&self, docs: &[String]) -> Result<(usize, usize, usize), String> {
        let a = self.audit(docs)?;
        Ok((a.accepted, a.stopped, a.failed))
    }

    /// Report the first rejected postcondition with a reproducible input.
    pub fn audit(&self, docs: &[String]) -> Result<Audit, String> {
        let p = self.program;
        let fields = &p.spec.fields;
        let mut count = 1;
        let mut keys = Vec::new();
        for (i, f) in fields.iter().enumerate().rev() {
            let size=f.domain.size().filter(|&x| x<=MAX_STATES/count)
                .ok_or_else(||format!("完整输入空间超过 {MAX_STATES} 种，不能声称穷举通过。可用 verify 核对提供的事件"))?;
            keys.push(Key {
                input: i,
                size,
                stride: count,
            });
            count *= size;
        }
        keys.reverse();
        let mut row = vec![0; fields.len()];
        let mut cache = Cache::new(docs, &p.spec.texts);
        let mut report = Audit::default();
        let input_count = count;
        if let Some(s) = &p.spec.series {
            if s.initial.is_empty() {
                return Err("穷举集合需要源码内有初值".into());
            }
            if s.write.is_some() {
                for _ in &s.initial {
                    count = count
                        .checked_mul(usize::from(s.max) + 1)
                        .filter(|&x| x <= MAX_STATES)
                        .ok_or("集合前态与事件的组合超过 4096，改用 verify 回放实际事件")?;
                }
            }
            if count * s.initial.len() > 8_000_000 {
                return Err("穷举工作量过大，请用 verify".into());
            }
        }
        for i in 0..count {
            assign(&keys, fields, &mut row, i);
            let mut clean = Cache::new(docs, &p.spec.texts);
            let mut seed = vec![];
            if let Some(s) = &p.spec.series {
                seed = s.initial.clone();
                if s.write.is_some() {
                    let mut state = i / input_count;
                    for digit in seed.iter_mut().rev() {
                        *digit = (state % (usize::from(s.max) + 1)) as u16;
                        state /= usize::from(s.max) + 1;
                    }
                }
                cache = Cache::new(docs, &p.spec.texts);
                cache.pool = Some(Box::new(Store::new(
                    seed.clone(),
                    s.max,
                    s.write.is_some(),
                    Policy::Auto,
                    0,
                )?));
                clean.pool = Some(Box::new(Store::new(
                    seed.clone(),
                    s.max,
                    s.write.is_some(),
                    Policy::Reference,
                    0,
                )?));
            }
            let actual = self
                .step(&mut cache, &row)
                .map_err(|e| format!("第 {} 种组合，{e}", i + 1))?;
            let original = self.direct(&mut clean, &row)?;
            if render(&p.spec, &cache, &actual, i + 1)?
                != render(&p.spec, &clean, &original, i + 1)?
                || cache.pool.as_ref().map(|s| s.values())
                    != clean.pool.as_ref().map(|s| s.values())
            {
                return Err(format!("第 {} 种组合与直接执行不一致", i + 1));
            }
            match actual.status {
                0 => report.accepted += 1,
                n if n < 0 => report.stopped += 1,
                status => {
                    report.failed += 1;
                    if report.counterexample.is_none() {
                        let check = status as usize - 1;
                        let mut example = format!(
                            "首个反例 · 第 {} 行验收未通过 · {}",
                            p.checks[check].1, p.spec.tests[check]
                        );
                        if !seed.is_empty() {
                            let init = seed
                                .iter()
                                .map(|n| n.to_string())
                                .collect::<Vec<_>>()
                                .join(", ");
                            write!(example, "\n初值 {init}").unwrap();
                        }
                        if !row.is_empty() {
                            let inputs = fields
                                .iter()
                                .zip(&row)
                                .map(|(f, &v)| show(&p.spec, f.domain.ty(), v))
                                .collect::<Vec<_>>()
                                .join(", ");
                            write!(example, "\n例 {inputs}").unwrap();
                        }
                        report.counterexample = Some(example);
                    }
                }
            }
        }
        Ok(report)
    }
    pub fn explain(&self) -> String {
        let mut txt = String::new();
        let p = self.optimized();
        writeln!(
            txt,
            "一体 {} · {}\n发心 {}",
            p.spec.name, p.spec.revision, p.spec.intent
        )
        .unwrap();
        if let Some(s) = &p.spec.series {
            writeln!(
                txt,
                "集合 {} · 0..{} · 初值 {} 项 · 事件之间保留已提交状态",
                s.name,
                s.max,
                s.initial.len()
            )
            .unwrap();
            if let Some(w) = s.write {
                writeln!(
                    txt,
                    "变更 {}[{}] = {} 当 {} · 验收后提交，失败清除派生知识",
                    s.name,
                    p.spec.fields[w.at].name,
                    p.spec.fields[w.value].name,
                    p.spec.fields[w.when].name
                )
                .unwrap();
            }
            txt.push_str(&self.proof.report);
            let labels = s
                .keys
                .iter()
                .map(|key| match key {
                    crate::stream::Key::Field(i) => p.spec.fields[*i].name.clone(),
                    crate::stream::Key::Shift(i, k) => format!("{}{k:+}", p.spec.fields[*i].name),
                    crate::stream::Key::Fixed(k) => k.to_string(),
                })
                .collect::<Vec<_>>();
            if !labels.is_empty() {
                writeln!(
                    txt,
                    "共用 {} 组聚合 · 阈值 {} · 同阈值合并求和与计数",
                    labels.len(),
                    labels.join("、")
                )
                .unwrap();
                writeln!(
                    txt,
                    "反身 · 先整扫，再更新差量。阈值频繁变化可建立{}，切换时独立重算核对。",
                    if s.write.is_some() {
                        "动态索引"
                    } else {
                        "静态前缀"
                    }
                )
                .unwrap();
            }
        }
        for (i, msg) in p.spec.vetoes.iter().enumerate() {
            writeln!(
                txt,
                "守 {} · 每次重验，失败则止「{}」并清除查询缓存",
                i + 1,
                msg
            )
            .unwrap();
        }
        for (i, (b, plan)) in p.bindings.iter().zip(&self.plans).enumerate() {
            let kind = match b.role {
                Role::Know => "知",
                Role::Act => "行",
                Role::Evidence => "据",
            };
            write!(&mut txt, "{kind} {} · ", b.name).unwrap();
            if self.proof.omitted.get(i) == Some(&true) {
                writeln!(txt, "已由等价式吸收或无后续读取，不再求值").unwrap();
                continue;
            }
            match plan {
                Plan::Direct(reason) => writeln!(txt, "{reason}").unwrap(),
                Plan::Lookup(t) => {
                    writeln!(txt, "核对 {} 种输入 → {} 个表项", t.states, t.values.len()).unwrap();
                    if !t.removed.is_empty() {
                        writeln!(txt, "  在声明范围内可忽略 {}", t.removed.join("、")).unwrap();
                    }
                    for x in &t.examples {
                        writeln!(txt, "  {x}").unwrap();
                    }
                }
            }
        }
        for (i, msg) in p.spec.tests.iter().enumerate() {
            writeln!(txt, "验 {} · 失败不交付「{}」", i + 1, msg).unwrap();
        }
        txt.push_str("止 · 每个事件仅交付已通过的结果与凭据\n");
        txt
    }
    pub fn step(&self, c: &mut Cache<'_>, x: &[i64]) -> Result<Frame, String> {
        self.run(c, x, true)
    }
    pub fn direct(&self, c: &mut Cache<'_>, x: &[i64]) -> Result<Frame, String> {
        self.run(c, x, false)
    }
    fn run(&self, c: &mut Cache<'_>, x: &[i64], optimized: bool) -> Result<Frame, String> {
        let p = if optimized {
            self.optimized()
        } else {
            self.program
        };
        let run = |c: &mut Cache<'_>| -> Result<Frame, String> {
            if x.len() != p.spec.fields.len()
                || !p
                    .spec
                    .fields
                    .iter()
                    .zip(x)
                    .all(|(f, v)| f.domain.accepts(*v))
            {
                return Err("输入越界或数量不符".into());
            }
            for (i, (e, n)) in p.guards.iter().enumerate() {
                if eval(e, x, c).map_err(|e| format!("第 {n} 行，{e}"))? == 0 {
                    return Ok(Frame {
                        status: -(i as i32) - 1,
                        values: Vec::new(),
                    });
                }
            }
            if let Some(s) = &p.spec.series {
                if c.pool.is_none() {
                    let opt = Opt {
                        policy: Some(if optimized {
                            Policy::Auto
                        } else {
                            Policy::Reference
                        }),
                        ..Opt::default()
                    };
                    c.bind(&p.spec, &opt)?;
                }
                let pool = c.pool.as_deref_mut().ok_or("未绑定集合")?;
                pool.begin(s, x)?;
                if optimized
                    && let Some(proof) = self.proof.limit
                    && pool.exceeds(proof.key.get(x), x[proof.field])
                {
                    return Ok(Frame {
                        status: proof.status,
                        values: vec![],
                    });
                }
                pool.observe(s, x);
            }
            let mut values = Vec::with_capacity(p.spec.outputs.len());
            let mut regs = Vec::with_capacity(x.len() + p.bindings.len());
            regs.extend_from_slice(x);
            for (j, b) in p.bindings.iter().enumerate() {
                let v = match &self.plans[j] {
                    Plan::Lookup(t) if optimized => t.value(&p.spec.fields, x),
                    _ => eval(&b.expr, &regs, c).map_err(|e| format!("第 {} 行，{e}", b.line))?,
                };
                regs.push(v);
                if b.role != Role::Know {
                    values.push(v);
                }
            }
            for (i, (e, n)) in p.checks.iter().enumerate() {
                if eval(e, &regs, c).map_err(|e| format!("第 {n} 行，{e}"))? == 0 {
                    return Ok(Frame {
                        status: i as i32 + 1,
                        values: Vec::new(),
                    });
                }
            }
            Ok(Frame { status: 0, values })
        };
        let result = run(c);
        if !matches!(&result,Ok(f) if f.status==0) {
            c.clear();
        } else {
            c.commit();
        }
        result
    }
}
