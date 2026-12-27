//! Retaining a plan hint is opt-in. Never persist any row, result or index.
//! Selection uses a deterministic work estimate, not the benchmark timer.
use crate::runtime::{Cache, Opt, for_rows};
use crate::stream::{Counts, Policy, Prior, Store};
use crate::{Program, compile};
use std::fmt::Write;

fn work(c: Counts, domain: u128) -> u128 {
    u128::from(c.visits) + u128::from(c.builds) * domain + u128::from(c.indexed)
}

pub fn study(program: &Program, opts: &Opt) -> Result<(String, Option<String>), String> {
    let spec = &program.spec;
    let def = spec.series.as_ref().ok_or("学习需要集合程序")?;
    if spec.documents
        || !opts.paths.is_empty()
        || opts.trace
        || opts.stats
        || opts.advice.is_some()
        || opts.profile.is_some()
        || opts.policy.is_some()
        || opts.audit_every.is_some()
    {
        return Err("学习只支持无查行的集合程序，选项限 --base 和 --input".into());
    }
    let initial = def.load(opts.base.as_deref())?;
    let n = initial.len();
    let engine = compile(program)?;
    let init = |data, policy| -> Result<Cache<'_>, String> {
        let mut c = Cache::new(&[], &spec.texts);
        c.pool = Some(Box::new(Store::new(
            data,
            def.max,
            def.write.is_some(),
            policy,
            0,
        )?));
        Ok(c)
    };
    let mut trials = Vec::new();
    for prior in [Prior::Normal, Prior::Early, Prior::Wait] {
        let mut c = init(initial.clone(), Policy::Auto)?;
        c.pool.as_mut().unwrap().start_with(prior);
        trials.push((prior, c));
    }
    let mut raw = init(initial, Policy::Reference)?;
    let (mut accepted, mut stopped, mut failed) = (0usize, 0usize, 0usize);
    for_rows(spec, opts, |seq, row| {
        let expected = engine.direct(&mut raw, row)?;
        match expected.status.cmp(&0) {
            std::cmp::Ordering::Equal => accepted += 1,
            std::cmp::Ordering::Less => stopped += 1,
            std::cmp::Ordering::Greater => failed += 1,
        }
        for (prior, c) in &mut trials {
            if engine.step(c, row)? != expected
                || c.pool.as_ref().unwrap().values() != raw.pool.as_ref().unwrap().values()
            {
                return Err(format!(
                    "事件 {seq} · {} 与直接计算不符，不保存经验",
                    prior.name()
                ));
            }
        }
        Ok(())
    })?;
    let mut msg = format!(
        "学习 · {} · 逐步核对回执与集合\n兑现 {accepted} · 止 {stopped} · 未通过 {failed}\n估算工作量 = 整扫、建表及校验访问项数 + 建表次数 × 值域大小 + 索引查询次数。单位不是时间。\n",
        spec.name
    );
    let mut best = (u128::MAX, Prior::Normal);
    let mut fallbacks = 0;
    for (prior, c) in trials {
        let counts = c.pool.unwrap().counts;
        let score = work(counts, u128::from(def.max) + 1);
        writeln!(
            msg,
            "{} · 估算 {score} · 访问 {} · 建表 {} · 校验 {}",
            prior.name(),
            counts.visits,
            counts.builds,
            counts.audits
        )
        .unwrap();
        fallbacks += counts.fallbacks;
        if score < best.0 {
            best = (score, prior);
        }
    }
    let prior = if failed > 0 || accepted == 0 || fallbacks > 0 {
        msg.push_str("存在验收失败、无兑现或发生回退，本次不保存经验。");
        None
    } else {
        write!(
            msg,
            "起步建议 · {}。仅记录源码标识、项数和建议，下次从新数据开始。",
            best.1.name()
        )
        .unwrap();
        Some(best.1.file(&spec.revision, n))
    };
    Ok((msg, prior))
}
