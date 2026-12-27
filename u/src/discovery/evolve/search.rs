//! Learn moves of the *searcher*, not numerical query results.
//! A signed d adds ± a copy shifted by |d|. Composed moves are induced
//! from successful derivations. Numbers that vary together become a slot.
use super::{Grid, R};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const WIDTH: usize = 32;
const BEAM: usize = 12;
const RADIX: i8 = 16;
const SLOT: i8 = 100;
const DEPTH: usize = 5;
const MAX_RULES: usize = 12;
pub(super) type Route = Vec<i8>;
#[derive(Default, Clone)]
pub(super) struct Grammar(pub Vec<Route>);
fn order(r: &mut [i8]) {
    r.sort_unstable_by_key(|x| (x.unsigned_abs(), *x));
}
pub(super) fn expand(steps: &[i8]) -> Option<Vec<i64>> {
    let mut p = vec![1i64];
    if steps.len() > 6 {
        return None;
    }
    for &c in steps {
        let d = c.unsigned_abs() as usize;
        if d == 0 || d > RADIX as usize || p.len() + d > WIDTH + 1 {
            return None;
        }
        let old = p.len();
        p.resize(old + d, 0);
        for j in (0..old).rev() {
            p[j + d] += i64::from(c.signum()) * p[j];
        }
    }
    Some(p)
}
pub(super) fn notation(a: &[i8]) -> String {
    a.iter()
        .map(|v| {
            let sign = if *v > 0 { "+" } else { "-" };
            let shift = if v.abs() > SLOT {
                format!("(p+{})", v.abs() - SLOT)
            } else if v.abs() == SLOT {
                "p".to_string()
            } else {
                v.abs().to_string()
            };
            format!("{sign}{shift}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}
impl Grammar {
    pub fn decode(doc: &str) -> R<Self> {
        let mut lines = doc.lines();
        if !matches!(lines.next(), Some("U5-SEARCH-1" | "U5-SEARCH-2")) {
            return Err("不是第五版搜索规则".into());
        }
        let mut macros = Vec::new();
        for row in lines {
            let mut rule = vec![];
            for token in row.split_ascii_whitespace() {
                let (sign, d) = if let Some(a) = token.strip_prefix('-') {
                    (-1, a)
                } else {
                    (1, token.strip_prefix('+').ok_or("规则需要正负号")?)
                };
                let x = if d == "p" {
                    SLOT
                } else if let Some(offset) = d.strip_prefix("(p+").and_then(|v| v.strip_suffix(')'))
                {
                    SLOT + offset
                        .parse::<i8>()
                        .ok()
                        .filter(|v| (1..RADIX).contains(v))
                        .ok_or("规则偏移须在 1 到 15")?
                } else {
                    d.parse::<i8>()
                        .ok()
                        .filter(|&n| (1..=RADIX).contains(&n))
                        .ok_or("搜索规则的移位须在 1 到 16 或写 p")?
                };
                rule.push(sign * x);
                if rule.len() > DEPTH {
                    return Err("搜索宏超过 5 步".into());
                }
            }
            if rule.len() < 2 || macros.len() == MAX_RULES || macros.contains(&rule) {
                return Err("仅接受 1 至 12 条各含 2 到 5 步的不重复规则".into());
            }
            if rule.iter().any(|v| v.abs() > SLOT) && !rule.iter().any(|v| v.abs() == SLOT) {
                return Err("含偏移的规则缺少基准 p".into());
            }
            macros.push(rule)
        }
        let g = Self(macros);
        if g.0.is_empty() || g.encode() != doc {
            return Err("搜索规则文本缺失或非标准".into());
        }
        Ok(g)
    }
    pub fn encode(&self) -> String {
        let mut s = if self.0.iter().flatten().any(|v| v.abs() > SLOT) {
            "U5-SEARCH-2\n"
        } else {
            "U5-SEARCH-1\n"
        }
        .to_owned();
        for r in &self.0 {
            s += &notation(r);
            s.push('\n')
        }
        s
    }
    // Keep the distance between two moving operands only when both
    // derivations support exactly the same distance. No extrapolated
    // parameter may escape the elementary shift or total order limits.
    pub fn extend_from(&self, left: &[i8], right: &[i8]) -> Option<Self> {
        if self.0.len() >= MAX_RULES
            || left.len() != right.len()
            || !(2..=DEPTH).contains(&left.len())
        {
            return None;
        }
        let mut base = None;
        let mut schema = vec![];
        for (&a, &b) in left.iter().zip(right) {
            if a == b {
                schema.push(a);
            } else {
                if a.signum() != b.signum() {
                    return None;
                }
                let &(x, y) = &*base.get_or_insert((a.abs(), b.abs()));
                let diff = a.abs() - x;
                if !(0..RADIX).contains(&diff) || b.abs() - y != diff {
                    return None;
                }
                schema.push((SLOT + diff) * a.signum());
            }
        }
        if self.0.contains(&schema) {
            return None;
        }
        let mut next = self.clone();
        next.0.push(schema);
        Some(next)
    }
    fn generalize(left: &[i8], right: &[i8]) -> Option<Route> {
        if left.len() < 2 || left.len() != right.len() {
            return None;
        }
        let mut schema = vec![];
        let mut param = None;
        for (&a, &b) in left.iter().zip(right) {
            if a == b {
                schema.push(a);
                continue;
            }
            let binding = (a.abs(), b.abs());
            if a.signum() != b.signum() || *param.get_or_insert(binding) != binding {
                return None;
            }
            schema.push(SLOT * a.signum())
        }
        Some(schema)
    }
    // Each pair of *different sources* gets at most one vote per schema.
    // Prefer small constant offsets, broad evidence, then low search rank.
    // Keep one representative of each signed slot pattern so a swarm of
    // adjacent constants cannot displace a different type of move.
    pub fn portfolio(groups: &[Vec<Route>]) -> R<Self> {
        let mut votes = BTreeMap::<Route, (usize, usize)>::new();
        for (i, g) in groups.iter().enumerate() {
            for h in &groups[..i] {
                let mut pair = BTreeMap::<Route, usize>::new();
                for (a, left) in g.iter().enumerate() {
                    for (b, right) in h.iter().enumerate() {
                        if let Some(v) = Self::generalize(left, right) {
                            let cost = a + b;
                            pair.entry(v)
                                .and_modify(|r| *r = (*r).min(cost))
                                .or_insert(cost);
                        }
                    }
                }
                for (v, score) in pair {
                    let item = votes.entry(v).or_default();
                    item.0 += 1;
                    item.1 += score;
                }
            }
        }
        let mut items: Vec<_> = votes.into_iter().collect();
        items.sort_by_key(|(schema, (support, cost))| {
            (
                !schema.iter().any(|v| v.abs() == SLOT),
                schema
                    .iter()
                    .filter(|v| v.abs() != SLOT)
                    .map(|v| v.unsigned_abs() as usize)
                    .sum::<usize>(),
                std::cmp::Reverse(*support),
                *cost,
                schema.len(),
            )
        });
        let mut shapes = BTreeSet::new();
        let mut picked: Vec<Route> = vec![];
        let mut covered = BTreeSet::new();
        for (schema, _) in items {
            if !schema.iter().any(|&v| v.abs() == SLOT)
                && expand(&schema).is_some_and(|p| covered.contains(&p))
            {
                continue;
            }
            let shape: Vec<i8> = schema
                .iter()
                .map(|&step| {
                    if step.abs() == SLOT {
                        step
                    } else {
                        step.signum()
                    }
                })
                .collect();
            if shapes.insert(shape) {
                for d in 1..=RADIX {
                    let path: Route = schema
                        .iter()
                        .map(|&x| if x.abs() == SLOT { x.signum() * d } else { x })
                        .collect();
                    if let Some(mask) = expand(&path) {
                        covered.insert(mask);
                    }
                }
                picked.push(schema);
            }
            if picked.len() == MAX_RULES {
                break;
            }
        }
        if picked.is_empty() {
            return Err("不同源程序未归纳出共同的多步变换，不写空规则".into());
        }
        Ok(Self(picked))
    }
    pub fn infer(traces: &[Route]) -> R<Self> {
        // Anti-unification preserves equality of changed operands. A pair
        // with two unrelated parameters cannot supply a one-slot macro.
        let mut votes = BTreeMap::<Route, usize>::new();
        for (i, left) in traces.iter().enumerate() {
            for right in &traces[..i] {
                if let Some(schema) = Self::generalize(left, right) {
                    *votes.entry(schema).or_default() += 1;
                }
            }
        }
        let mut winners: Vec<_> = votes.into_iter().collect();
        winners.sort_by_key(|(pattern, votes)| {
            std::cmp::Reverse((
                pattern.iter().any(|v| v.abs() == SLOT),
                *votes,
                pattern.len(),
            ))
        });
        if winners.is_empty() {
            return Err("不同源程序未归纳出共同的多步变换，不写空规则".into());
        }
        Ok(Self(
            winners
                .into_iter()
                .take(MAX_RULES)
                .map(|(r, _)| r)
                .collect(),
        ))
    }
    fn moves(&self) -> Vec<(Route, usize)> {
        let mut moves = vec![];
        for d in 1..=RADIX {
            moves.push((vec![-d], 0));
            moves.push((vec![d], 0));
        }
        for (index, recipe) in self.0.iter().enumerate() {
            for h in 1..=RADIX {
                let v = recipe
                    .iter()
                    .map(|c| {
                        if c.abs() >= SLOT {
                            c.signum() * (h + (c.abs() - SLOT))
                        } else {
                            *c
                        }
                    })
                    .collect();
                moves.push((v, index + 1));
                if !recipe.iter().any(|c| c.abs() == SLOT) {
                    break;
                }
            }
        }
        moves
    }
}

#[derive(Clone, Debug)]
pub(super) struct Trial {
    pub steps: Route,
    pub mask: Vec<i64>,
    pub round: usize,
    pub rule: usize,
    score: i64,
}
pub(super) struct Search {
    pub results: Vec<Trial>,
    pub tried: usize,
    pub log: String,
}
fn coords(g: &Grid) -> Vec<(usize, usize)> {
    let lo = WIDTH.min(g.nk / 3);
    let nx = g.nx.min(40);
    let nk = (g.nk - lo).min(48);
    let mut out = vec![];
    for i in 0..nx {
        let x = (2 * i + 1) * g.nx / (2 * nx);
        for j in 0..nk {
            let start = j * (g.nk - lo) / nk;
            let stop = (j + 1) * (g.nk - lo) / nk;
            let k = lo + start + ((i * 47 + j * 71) % (stop - start));
            out.push((x, k));
        }
    }
    out
}
fn score(g: &Grid, points: &[(usize, usize)], mask: &[i64]) -> i64 {
    let coeff: Vec<_> = mask
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, v)| v != 0)
        .collect();
    let mut bits = 0;
    let mut distinct = 0;
    for &(x, k) in points {
        let mut value = 0;
        for &(delay, f) in &coeff {
            value += f * g.f(x, k - delay)
        }
        if value != 0 {
            distinct += 1;
            bits += i64::from(64 - value.unsigned_abs().leading_zeros());
        }
    }
    (128 * distinct + bits * 3) * 1000 / (points.len() as i64)
        + 120 * (mask.len() as i64 - 1)
        + 65 * coeff.len() as i64
}
// Probe the neighbourhood of an already productive chain. The winning
// prefix may have crowded out a different sign in the original beam.
// Treat each signed shape evenly, then use the same estimate as search.
// Neither estimated cost nor training support confers correctness.
pub(super) fn neighbours(g: &Grid, winner: &[i8], trials: &[Trial]) -> Vec<Route> {
    let mut seen = BTreeSet::new();
    for t in trials
        .iter()
        .filter(|v| v.steps.len() == winner.len())
        .take(96)
    {
        seen.insert(t.steps.clone());
    }
    for at in 0..winner.len() {
        for delta in -RADIX..=RADIX {
            if delta != 0 {
                let mut other = winner.to_vec();
                other[at] = delta;
                order(&mut other);
                seen.insert(other);
            }
        }
    }
    let points = coords(g);
    let mut viable = vec![];
    for route in seen {
        if let Some(mask) = expand(&route)
            && mask.len() - 1 <= WIDTH.min(g.nk / 3)
        {
            viable.push((score(g, &points, &mask), mask.len(), route));
        }
    }
    viable.sort();
    let mut shapes = BTreeMap::<Route, usize>::new();
    let mut ordered = vec![];
    for (cost, _, route) in viable {
        let sign: Route = route.iter().map(|step| step.signum()).collect();
        let n = shapes.entry(sign).or_default();
        ordered.push((*n, cost, route));
        *n += 1;
    }
    ordered.sort();
    ordered.into_iter().map(|(_, _, r)| r).collect()
}
pub(super) fn search(g: &Grid, grammar: &Grammar, rounds: usize) -> R<Search> {
    use std::fmt::Write;
    if !(1..=DEPTH).contains(&rounds) {
        return Err("搜索轮数限 1 到 5".into());
    }
    let points = coords(g);
    let mut seen = BTreeSet::new();
    let mut log = String::new();
    let mut starts = vec![(vec![], 0)];
    let mut results = Vec::new();
    let moves = grammar.moves();
    for round in 1..=rounds {
        let mut next = vec![];
        for (path, prior) in &starts {
            for (prod, rule) in &moves {
                let mut route = path.clone();
                route.extend_from_slice(prod);
                order(&mut route);
                let Some(mask) = expand(&route) else { continue };
                if mask.len() - 1 > WIDTH.min(g.nk / 3) || !seen.insert(mask.clone()) {
                    continue;
                }
                let score = score(g, &points, &mask);
                next.push(Trial {
                    steps: route,
                    score,
                    mask,
                    round,
                    rule: if *prior > 0 { *prior } else { *rule },
                });
            }
        }
        if next.is_empty() {
            break;
        }
        next.sort_by_key(|r| (r.score, r.mask.len(), r.steps.len()));
        let best = &next[0];
        writeln!(
            log,
            "第 {round} 轮 · {} 种新算子 · 当前 {} · 估分 {} · 引用规则 {}",
            next.len(),
            notation(&best.steps),
            best.score,
            best.rule
        )
        .unwrap();
        starts = next
            .iter()
            .take(BEAM)
            .map(|t| (t.steps.clone(), t.rule))
            .collect();
        results.extend(next);
    }
    results.sort_by_key(|r| (r.score, r.mask.len(), r.steps.len()));
    Ok(Search {
        results,
        tried: seen.len(),
        log,
    })
}
