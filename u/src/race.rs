//! Measure the optimized native program, not the interpreter. Revalidate
//! the entire training stream and save a choice only, never a previous answer.
use crate::runtime::{Cache, Opt, Policy, Reply, Spec, Store, for_rows};
use std::{fmt::Write as _, hint::black_box, time::Instant};

pub const ROUNDS: usize = 7;
pub struct Race {
    pub times: [[u64; ROUNDS]; 5],
    pub medians: [u64; 5],
    pub chosen: Policy,
}
pub fn select(mut timed: impl FnMut(Policy) -> Result<u64, String>) -> Result<Race, String> {
    let mut measured = [[0; 5]; ROUNDS];
    for (round, row) in measured.iter_mut().enumerate() {
        for j in 0..5 {
            let i = (j + round) % 5;
            row[i] = timed(Policy::TRIALS[i])?;
        }
    }
    let times = std::array::from_fn(|i| std::array::from_fn(|r| measured[r][i]));
    let medians = times.map(|mut x| {
        x.sort_unstable();
        x[ROUNDS / 2]
    });
    let best = (0..5).min_by_key(|&i| medians[i]).unwrap();
    // Retain auto for a small lead, noise or timer quantisation.
    let chosen =
        if medians[best] == 0 || u128::from(medians[best]) * 105 >= u128::from(medians[0]) * 100 {
            Policy::Auto
        } else {
            Policy::TRIALS[best]
        };
    Ok(Race {
        times,
        medians,
        chosen,
    })
}

type Kernel<const N: usize, const M: usize> =
    fn(&mut Cache<'_>, &[i64; N]) -> Result<Reply<M>, &'static str>;
pub fn calibrate<const N: usize, const M: usize>(
    spec: &Spec,
    opts: &Opt,
    step: Kernel<N, M>,
    original: Kernel<N, M>,
    out: Option<&str>,
) -> Result<i32, String> {
    let wall = Instant::now();
    let s = spec.series.as_ref().ok_or("计时选路需要集合程序")?;
    if spec.documents
        || !opts.paths.is_empty()
        || opts.profile.is_some()
        || opts.advice.is_some()
        || opts.policy.is_some()
        || opts.audit_every.is_some()
        || opts.stats
        || opts.trace
    {
        return Err("计时选路仅用于无查行的集合程序，选项限 --base 和 --input".to_owned());
    }
    let initial = s.load(opts.base.as_deref())?;
    let mut rows = Vec::<[i64; N]>::new();
    for_rows(spec, opts, |i, row| {
        if i > 1_000_000 || i.saturating_mul(std::mem::size_of::<[i64; N]>()) > 64 * 1024 * 1024 {
            return Err(
                "训练输入过大，请选取不超过一百万条、解码后不超过 64 MiB 的代表事件".into(),
            );
        }
        rows.push(row.try_into().map_err(|_| "输入列错位")?);
        Ok(())
    })?;
    let make = |p| {
        let mut c = Cache::new(&[], &spec.texts);
        c.pool = Some(Box::new(Store::trusted(
            initial.clone(),
            s.max,
            s.write.is_some(),
            p,
            0,
        )));
        c
    };
    let mut reference = make(Policy::Reference);
    let mut trials = Policy::TRIALS.map(make);
    let mut ok = 0;
    let mut fail = 0;
    for (i, row) in rows.iter().enumerate() {
        let expected = original(&mut reference, row)?;
        ok += usize::from(expected.status == 0);
        fail += usize::from(expected.status > 0);
        for (j, c) in trials.iter_mut().enumerate() {
            let output = step(c, row)?;
            let store = c.pool.as_ref().unwrap();
            if output != expected
                || store.values() != reference.pool.as_ref().unwrap().values()
                || store.counts.fallbacks != 0
            {
                return Err(format!(
                    "第 {} 个事件的 {} 路径核对失败，不生成建议",
                    i + 1,
                    Policy::TRIALS[j].tag()
                ));
            }
        }
    }
    drop(reference);
    drop(trials);
    if ok == 0 || fail > 0 {
        eprintln!("训练集有验收失败或没有任何兑现，未生成计时建议");
        return Ok(3);
    }
    let measure = |p, n: usize| -> Result<u64, String> {
        let mut contexts = (0..n).map(|_| make(p)).collect::<Vec<_>>();
        let start = Instant::now();
        for ctx in &mut contexts {
            for row in black_box(&rows) {
                black_box(step(ctx, row)?);
            }
            black_box(ctx.pool.as_ref().unwrap().values());
        }
        let ns = start.elapsed().as_nanos() as u64;
        Ok((ns + n as u64 / 2) / n as u64)
    };
    // Avoid letting one or two timer ticks decide small programs. Contexts
    // are distinct cold starts. Bound the simultaneous working set per plan.
    let mut repeats = [1; 5];
    for (i, p) in Policy::TRIALS.into_iter().enumerate() {
        let ns = measure(p, 1)?.max(1);
        let bytes = initial.len() * 2
            + std::mem::size_of::<Store>()
            + if matches!(p, Policy::Auto | Policy::Tree) {
                (s.max as usize + 2) * 8
            } else {
                0
            };
        let max_count = (16_777_216 / bytes).clamp(1, 1024);
        repeats[i] = (50_000 / ns).clamp(1, max_count as u64) as usize;
    }
    let results = select(|p| {
        let i = Policy::TRIALS.iter().position(|&q| q == p).unwrap();
        measure(p, repeats[i])
    })?;
    let mut text = format!(
        "实测选路 · {} · {} 项 · {} 条训练事件\n核对原式回执和提交状态，五条路径一致。每次清空派生状态后从头执行，单位 ns。\n",
        spec.name,
        initial.len(),
        rows.len()
    );
    for (i, p) in Policy::TRIALS.iter().enumerate() {
        writeln!(
            text,
            "{} · 中位 {} · {:?} · 每轮 {} 次",
            p.tag(),
            results.medians[i],
            results.times[i],
            repeats[i]
        )
        .unwrap()
    }
    let p = results.chosen;
    writeln!(
        text,
        "计时建议 · {}。领先不超过 5% 时保留 auto。训练与核对合计 {} ns，不含编译。",
        p.tag(),
        wall.elapsed().as_nanos()
    )
    .unwrap();
    if let Some(path) = out {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("不能创建新建议文件，{e}"))?;
        f.write_all(p.profile(&spec.revision, initial.len()).as_bytes())
            .map_err(|e| e.to_string())?;
        writeln!(text, "已保存计时建议 · {path}").unwrap()
    }
    print!("{text}");
    Ok(0)
}
