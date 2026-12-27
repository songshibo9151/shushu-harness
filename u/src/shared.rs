//! Interleave independently parsed U programs against one owner-supplied
//! collection. No name-based global cache, disk index, or receipt reuse.
use crate::{
    Engine, Program, compile,
    runtime::{self, Cache, Frame, Opt, Policy, Store},
    stream::Counts,
};
use std::io::{BufRead, Write};

pub struct Session<'a> {
    programs: Vec<Engine<'a>>,
    ctx: Cache<'a>,
    mirror: Option<Cache<'a>>,
    closed: bool,
}
impl<'a> Session<'a> {
    pub fn open(
        programs: &'a [Program],
        base: Option<&str>,
        plan: Policy,
        verify: bool,
    ) -> Result<Self, String> {
        if !(2..=64).contains(&programs.len()) {
            return Err("共用会话需要 2 至 64 个程序".into());
        }
        let first = programs[0].spec.series.as_ref().ok_or("共用会话需要集合")?;
        let mut editable = false;
        for (i, p) in programs.iter().enumerate() {
            let s = p.spec.series.as_ref().ok_or("每个程序都要声明集合")?;
            if p.spec.documents
                || first.name != s.name
                || first.max != s.max
                || (base.is_none() && s.initial != first.initial)
            {
                return Err("共用会话的集合名、值域和有效初值必须相同，且不能包含查行".into());
            }
            if programs[..i].iter().any(|q| q.spec.name == p.spec.name) {
                return Err(format!("程序名重复「{}」", p.spec.name));
            }
            editable |= s.write.is_some();
        }
        let data = first.load(base)?;
        let mut ctx = Cache::new(&[], &[]);
        let mirror = if verify {
            let mut original = Cache::new(&[], &[]);
            original.pool = Some(Box::new(Store::new(
                data.clone(),
                first.max,
                editable,
                Policy::Reference,
                0,
            )?));
            Some(original)
        } else {
            None
        };
        ctx.pool = Some(Box::new(Store::new(data, first.max, editable, plan, 0)?));
        Ok(Self {
            programs: programs.iter().map(compile).collect::<Result<_, _>>()?,
            ctx,
            mirror,
            closed: false,
        })
    }
    pub fn counts(&self) -> Counts {
        self.ctx.pool.as_ref().expect("bound").counts
    }
    pub fn invalidate(&mut self) {
        self.ctx.clear();
        if let Some(c) = &mut self.mirror {
            c.clear()
        }
    }
    pub fn step(&mut self, name: &str, inputs: &[i64]) -> Result<Frame, String> {
        if self.closed {
            return Err("会话已关闭，需重新绑定事实".into());
        }
        let Some(engine) = self.programs.iter().find(|e| e.program.spec.name == name) else {
            self.invalidate();
            return Err(format!("未登记的程序「{name}」"));
        };
        let result = engine.step(&mut self.ctx, inputs);
        if let Some(other) = &mut self.mirror {
            let expected = engine.direct(other, inputs);
            if expected != result
                || self.ctx.pool.as_ref().unwrap().values() != other.pool.as_ref().unwrap().values()
            {
                self.closed = true;
                self.invalidate();
                return Err("跨任务回执或提交状态不一致，关闭会话".into());
            }
        }
        result
    }
}

pub fn dispatch(programs: &[Program], opt: &Opt, verify: bool) -> Result<i32, String> {
    if !opt.paths.is_empty()
        || opt.audit_every.is_some()
        || opt.profile.is_some()
        || opt.advice.is_some()
    {
        return Err("share 支持 --base、--input、--plan、--verify、--stats 和 --trace".into());
    }
    let mut session = Session::open(
        programs,
        opt.base.as_deref(),
        opt.policy.unwrap_or_default(),
        verify,
    )?;
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut seq = 0;
    let mut status = 0;
    let mut consume = |p: &Program, row: &[i64]| -> Result<(), String> {
        seq += 1;
        let before = session.counts();
        let frame = session.step(&p.spec.name, row)?;
        status = status.max(if frame.status > 0 { 3 } else { 0 });
        let receipt = runtime::render(&p.spec, &session.ctx, &frame, seq)?;
        writeln!(out, "{receipt}").map_err(|e| e.to_string())?;
        if opt.input.as_deref() == Some("-") {
            out.flush().map_err(|e| e.to_string())?
        }
        if opt.trace {
            let after = session.counts();
            if frame.status == 0 {
                eprintln!(
                    "共用 #{seq} · {} · 复用 {} · 整扫访问 {} · 提交 {}",
                    p.spec.name,
                    after.hits - before.hits,
                    after.visits - before.visits,
                    after.writes - before.writes
                );
            } else {
                eprintln!(
                    "共用 #{seq} · {} · 未提交，所有任务清除派生知识",
                    p.spec.name
                );
            }
        }
        Ok(())
    };
    if let Some(path) = opt.input.as_deref() {
        let reader: Box<dyn BufRead> = if path == "-" {
            Box::new(std::io::stdin().lock())
        } else {
            Box::new(std::io::BufReader::new(
                std::fs::File::open(path).map_err(|e| format!("无法读取事件，{e}"))?,
            ))
        };
        for (i, line) in reader.lines().enumerate() {
            let line = line.map_err(|e| e.to_string())?;
            if line.is_empty() {
                continue;
            }
            let mut it = line.trim_start_matches('\u{feff}').split('\t');
            let name = it.next().unwrap_or_default();
            let p = programs
                .iter()
                .find(|p| p.spec.name == name)
                .ok_or_else(|| format!("第 {} 行程序名无效", i + 1))?;
            let mut values = Vec::with_capacity(p.spec.fields.len());
            for field in &p.spec.fields {
                let (label, raw) = it
                    .next()
                    .and_then(|v| v.split_once('='))
                    .ok_or_else(|| format!("第 {} 行需要 名称=值", i + 1))?;
                if label != field.name {
                    return Err(format!("第 {} 行应为「{}」", i + 1, field.name));
                }
                values.push(
                    field
                        .domain
                        .parse(raw, &p.spec.texts)
                        .ok_or_else(|| format!("第 {} 行「{}」越界", i + 1, label))?,
                );
            }
            if it.next().is_some() {
                return Err(format!("第 {} 行有多余字段", i + 1));
            }
            consume(p, &values)?;
        }
    } else {
        for round in 0..programs
            .iter()
            .map(|p| p.spec.examples.len().max(1))
            .max()
            .unwrap()
        {
            for p in programs {
                if let Some(row) = p.spec.examples.get(round) {
                    consume(p, row)?
                } else if round == 0 && p.spec.fields.is_empty() {
                    consume(p, &[])?
                } else if round == 0 {
                    return Err(format!("{} 缺少内置例，请提供 --input", p.spec.name));
                }
            }
        }
    }
    if seq == 0 {
        return Err("未收到事件".into());
    }
    out.flush().map_err(|e| e.to_string())?;
    if opt.stats || opt.trace {
        eprintln!("{}", session.counts().display())
    }
    if verify {
        eprintln!("跨任务核对 · {seq} 条回执与每步提交状态均和原式一致")
    }
    Ok(status)
}
