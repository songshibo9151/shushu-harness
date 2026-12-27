//! Standard-library-only runtime. This file is embedded in native executables.
pub use crate::stream::{Key, Policy, Series, Store, Write as EditRule};
use std::{
    fmt::Write as _,
    fs,
    io::{self, BufRead, Write},
    path::Path,
};

pub type Fault = &'static str;
pub type ResultV = Result<i64, Fault>;
pub const MAX_SLOTS: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Num,
    Bool,
    Text,
    Lines,
}
#[derive(Clone, Debug)]
pub enum Domain {
    Bool,
    Num(i64, i64),
    Text(Vec<i64>),
}
#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub domain: Domain,
}
#[derive(Clone, Debug)]
pub struct Output {
    pub name: String,
    pub ty: Ty,
    pub evidence: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Spec {
    pub series: Option<Series>,
    pub name: String,
    pub intent: String,
    pub revision: String,
    pub fields: Vec<Field>,
    pub texts: Vec<String>,
    pub outputs: Vec<Output>,
    pub vetoes: Vec<String>,
    pub tests: Vec<String>,
    pub examples: Vec<Vec<i64>>,
    pub documents: bool,
}

impl Domain {
    pub fn ty(&self) -> Ty {
        match self {
            Self::Num(..) => Ty::Num,
            Self::Bool => Ty::Bool,
            Self::Text(_) => Ty::Text,
        }
    }
    pub fn accepts(&self, v: i64) -> bool {
        match self {
            Self::Num(lo, hi) => (*lo..=*hi).contains(&v),
            Self::Bool => (0..=1).contains(&v),
            Self::Text(a) => a.contains(&v),
        }
    }
    pub(crate) fn parse(&self, s: &str, texts: &[String]) -> Option<i64> {
        let v = match self {
            Self::Bool => match s {
                "真" | "1" | "true" => 1,
                "假" | "0" | "false" => 0,
                _ => return None,
            },
            Self::Num(..) => s.parse().ok()?,
            Self::Text(_) => texts.iter().position(|t| t == s)? as i64,
        };
        self.accepts(v).then_some(v)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply<const N: usize> {
    pub status: i32,
    pub values: [i64; N],
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub status: i32,
    pub values: Vec<i64>,
}
impl<const N: usize> From<Reply<N>> for Frame {
    fn from(r: Reply<N>) -> Self {
        Self {
            status: r.status,
            values: if r.status == 0 {
                r.values.to_vec()
            } else {
                Vec::new()
            },
        }
    }
}

// A cache belongs to a single immutable document set and reader session.
// Only pure queries are cached. Invalidating every slot is intentional at a boundary.
pub struct Cache<'a> {
    pub pool: Option<Box<Store>>,
    docs: &'a [String],
    texts: &'a [String],
    slots: Vec<Option<Vec<u32>>>,
    pub scans: u64,
    pub hits: u64,
    pub resets: u64,
}
impl<'a> Cache<'a> {
    pub fn new(docs: &'a [String], texts: &'a [String]) -> Self {
        let size = docs.len().saturating_mul(texts.len()).min(MAX_SLOTS);
        Self {
            pool: None,
            docs,
            texts,
            slots: vec![None; size],
            scans: 0,
            hits: 0,
            resets: 0,
        }
    }
    #[inline]
    pub fn clear(&mut self) {
        if let Some(s) = self.pool.as_deref_mut() {
            s.reject();
        }
        self.slots.fill(None);
        self.resets += 1;
    }
    pub fn query(&mut self, volume: i64, word: i64) -> ResultV {
        let i = volume
            .checked_sub(1)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("卷号从 1 开始")?;
        let body = self.docs.get(i).ok_or("文稿未绑定或卷号越界")?;
        let kw = self.texts.get(word as usize).ok_or("词编号越界")?;
        if kw.is_empty() {
            return Err("检索词不能为空");
        }
        let slot = i * self.texts.len() + word as usize;
        let cell = self.slots.get_mut(slot).ok_or("文稿和文本组合超过容量")?;
        if cell.is_none() {
            let rows = body
                .lines()
                .enumerate()
                .filter_map(|(i, l)| l.contains(kw).then_some((i + 1) as u32))
                .collect();
            *cell = Some(rows);
            self.scans += 1;
        } else {
            self.hits += 1;
        }
        Ok(slot as i64)
    }
    #[inline]
    pub fn rows(&self, slot: i64) -> Result<&[u32], Fault> {
        self.slots
            .get(slot as usize)
            .and_then(Option::as_deref)
            .ok_or("无有效行号，旧结果不可用")
    }
    #[inline]
    pub fn count(&self, slot: i64) -> ResultV {
        Ok(self.rows(slot)?.len() as i64)
    }
    pub fn snapshot(&self) -> (u64, u64, u64) {
        (self.scans, self.hits, self.resets)
    }
    pub fn bind(&mut self, s: &Spec, opts: &Opt) -> Result<(), String> {
        if let Some(spec) = s.series.as_ref() {
            let data = spec.load(opts.base.as_deref())?;
            let mut policy = opts.policy.unwrap_or_default();
            if let Some(path) = opts.profile.as_deref() {
                if opts.policy.is_some() || opts.advice.is_some() {
                    return Err("--profile、--plan 和 --advice 只可选一个".into());
                }
                policy = Policy::read(path, &s.revision, data.len())?;
                if opts.trace || opts.stats {
                    eprintln!("采用计时建议 · {} · 重新读取全部数据", policy.tag())
                }
            }
            let prior = if let Some(path) = opts.advice.as_deref() {
                if opts.policy.is_some() {
                    return Err("--advice 与 --plan 不能同时使用".into());
                }
                Some(crate::stream::Prior::read(path, &s.revision, data.len())?)
            } else {
                None
            };
            self.pool = Some(Box::new(Store::new(
                data,
                spec.max,
                spec.write.is_some(),
                policy,
                opts.audit_every.unwrap_or_default(),
            )?));
            if let Some(prior) = prior {
                if opts.trace || opts.stats {
                    eprintln!("采用起步经验 · {} · 所有集合数据重新读取", prior.name());
                }
                self.pool.as_mut().unwrap().start_with(prior);
            }
        } else if opts.base.is_some()
            || opts.profile.is_some()
            || opts.policy.is_some()
            || opts.audit_every.is_some()
            || opts.advice.is_some()
        {
            return Err("--base、--plan、--advice 和 --audit-every 只用于集合程序".into());
        }
        Ok(())
    }
    #[inline]
    pub fn commit(&mut self) {
        if let Some(s) = self.pool.as_deref_mut() {
            s.accept();
        }
    }
}

#[inline]
pub fn add(a: i64, b: i64) -> ResultV {
    a.checked_add(b).ok_or("加法溢出")
}
#[inline]
pub fn sub(a: i64, b: i64) -> ResultV {
    a.checked_sub(b).ok_or("减法溢出")
}
#[inline]
pub fn mul(a: i64, b: i64) -> ResultV {
    a.checked_mul(b).ok_or("乘法溢出")
}
#[inline]
pub fn div(a: i64, b: i64) -> ResultV {
    if b == 0 {
        Err("除数为零")
    } else {
        a.checked_div(b).ok_or("除法溢出")
    }
}
#[inline]
pub fn rem(a: i64, b: i64) -> ResultV {
    if b == 0 {
        Err("除数为零")
    } else {
        a.checked_rem(b).ok_or("取余溢出")
    }
}
#[inline]
pub fn neg(a: i64) -> ResultV {
    a.checked_neg().ok_or("取负溢出")
}

pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            x if x < ' ' => {
                write!(&mut out, "\\u{:04x}", x as u32).unwrap();
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
pub fn render(spec: &Spec, ctx: &Cache<'_>, frame: &Frame, seq: usize) -> Result<String, String> {
    let code = frame.status;
    let outcome = match code.cmp(&0) {
        std::cmp::Ordering::Equal => "兑现",
        std::cmp::Ordering::Less => "止",
        std::cmp::Ordering::Greater => "未通过",
    };
    let mut out = format!(
        "{{\"一体\":{},\"版本\":{},\"序\":{},\"状态\":{}",
        quote(&spec.name),
        quote(&spec.revision),
        seq,
        quote(outcome)
    );
    if code != 0 {
        let msg = if code < 0 {
            &spec.vetoes[(-code - 1) as usize]
        } else {
            &spec.tests[(code - 1) as usize]
        };
        write!(&mut out, ",\"原因\":{}", quote(msg)).unwrap();
    } else {
        if spec.outputs.len() != frame.values.len() {
            return Err("输出数量和约定不符".into());
        }
        for evidence in [false, true] {
            out.push_str(if evidence { ",\"据\":{" } else { ",\"行\":{" });
            let mut first = true;
            for (field, v) in spec.outputs.iter().zip(&frame.values) {
                if field.evidence != evidence {
                    continue;
                }
                if !first {
                    out.push(',');
                }
                first = false;
                out.push_str(&quote(&field.name));
                out.push(':');
                match field.ty {
                    Ty::Num => write!(&mut out, "{v}").unwrap(),
                    Ty::Bool => out.push_str(if *v != 0 { "true" } else { "false" }),
                    Ty::Text => {
                        out.push_str(&quote(spec.texts.get(*v as usize).ok_or("文本结果越界")?))
                    }
                    Ty::Lines => write!(&mut out, "{:?}", ctx.rows(*v)?).unwrap(),
                }
            }
            out.push('}');
        }
    }
    out.push('}');
    Ok(out)
}

// Pre-escape invariant JSON labels once for a stream of numeric receipts.
// Text/line outputs keep the general renderer. Both sides of the process
// comparison use this encoder and the same input validation.
struct Numeric {
    head: String,
    labels: Vec<(String, usize, Ty)>,
    tail: &'static str,
    stopped: Vec<String>,
    failed: Vec<String>,
}
impl Numeric {
    fn new(s: &Spec) -> Option<Self> {
        if s.outputs
            .iter()
            .any(|o| matches!(o.ty, Ty::Lines | Ty::Text))
        {
            return None;
        }
        let head = format!(
            "{{\"一体\":{},\"版本\":{},\"序\":",
            quote(&s.name),
            quote(&s.revision)
        );
        let mut labels = vec![];
        let mut tail = "},\"据\":{}}";
        for audit in [false, true] {
            let mut sep = if audit {
                "},\"据\":{"
            } else {
                ",\"状态\":\"兑现\",\"行\":{"
            };
            for (i, field) in s
                .outputs
                .iter()
                .enumerate()
                .filter(|(_, f)| f.evidence == audit)
            {
                if audit {
                    tail = "}}"
                }
                labels.push((format!("{sep}{}:", quote(&field.name)), i, field.ty));
                sep = ",";
            }
        }
        let causes = |v: &[String], kind: &str| {
            v.iter()
                .map(|m| format!(",\"状态\":\"{kind}\",\"原因\":{}}}", quote(m)))
                .collect::<Vec<_>>()
        };
        Some(Self {
            head,
            labels,
            tail,
            stopped: causes(&s.vetoes, "止"),
            failed: causes(&s.tests, "未通过"),
        })
    }
    fn line(&self, out: &mut String, f: &Frame, n: usize) -> Result<(), String> {
        out.clear();
        out.push_str(&self.head);
        write!(out, "{n}").unwrap();
        if f.status != 0 {
            let messages = if f.status < 0 {
                &self.stopped
            } else {
                &self.failed
            };
            out.push_str(
                messages
                    .get(f.status.unsigned_abs() as usize - 1)
                    .ok_or("状态越界")?,
            );
            return Ok(());
        }
        if self.labels.len() != f.values.len() {
            return Err("输出数量和约定不符".into());
        }
        for (label, i, ty) in &self.labels {
            out.push_str(label);
            let v = f.values[*i];
            if *ty == Ty::Bool {
                out.push_str(if v != 0 { "true" } else { "false" })
            } else {
                write!(out, "{v}").unwrap()
            }
        }
        out.push_str(self.tail);
        Ok(())
    }
}
pub fn read_doc(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("文稿 {} 无法读取，{e}", path.display()))?;
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return Err("文稿需要是 64 MiB 内的普通 UTF-8 文件".into());
    }
    fs::read_to_string(path).map_err(|e| format!("文稿 {} 读取失败，{e}", path.display()))
}

#[derive(Default)]
pub struct Opt {
    pub advice: Option<String>,
    pub profile: Option<String>,
    pub base: Option<String>,
    pub policy: Option<Policy>,
    pub audit_every: Option<u64>,
    pub paths: Vec<String>,
    pub input: Option<String>,
    pub trace: bool,
    pub stats: bool,
}
impl Opt {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut opts = Self::default();
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--profile" if opts.profile.is_none() => {
                    opts.profile = Some(args.next().ok_or("--profile 缺少路径")?.clone())
                }
                "--advice" if opts.advice.is_none() => {
                    opts.advice = Some(args.next().ok_or("--advice 缺少路径")?.clone())
                }
                "--base" if opts.base.is_none() => {
                    opts.base = Some(args.next().ok_or("缺少初值文件")?.clone())
                }
                "--plan" if opts.policy.is_none() => {
                    opts.policy = Some(Policy::parse(args.next().ok_or("缺少计划")?)?)
                }
                "--audit-every" if opts.audit_every.is_none() => {
                    opts.audit_every = Some(
                        args.next()
                            .and_then(|x| x.parse::<u64>().ok())
                            .filter(|&n| n > 0)
                            .ok_or("--audit-every 需要正整数")?,
                    );
                }
                "--doc" => opts
                    .paths
                    .push(args.next().ok_or("--doc 后缺少文件")?.clone()),
                "--input" if opts.input.is_none() => {
                    opts.input = Some(args.next().ok_or("--input 后缺少 TSV 路径或 -")?.clone())
                }
                "--trace" => opts.trace = true,
                "--stats" => opts.stats = true,
                _ => return Err(format!("不认识或重复的参数 {flag}")),
            }
        }
        Ok(opts)
    }
    pub fn books(&self, s: &Spec) -> Result<Vec<String>, String> {
        if !s.documents && !self.paths.is_empty() {
            return Err("此程序未使用查行，不需要文稿".into());
        }
        if self.paths.len() > 64 || self.paths.len().saturating_mul(s.texts.len()) > MAX_SLOTS {
            return Err("文稿数量或查询槽位过多".into());
        }
        let mut bytes = 0;
        let mut docs = Vec::new();
        for p in &self.paths {
            let doc = read_doc(Path::new(p))?;
            bytes += doc.len();
            if bytes > 128 * 1024 * 1024 {
                return Err("文稿合计超过 128 MiB".into());
            }
            docs.push(doc);
        }
        Ok(docs)
    }
}

// TSV header is mandatory. No partial rows or inherited inputs.
pub fn for_rows<F>(spec: &Spec, opt: &Opt, mut consume: F) -> Result<(), String>
where
    F: FnMut(usize, &[i64]) -> Result<(), String>,
{
    let Some(p) = &opt.input else {
        if spec.examples.is_empty() {
            if spec.fields.is_empty() {
                return consume(1, &[]);
            }
            return Err("没有内置例。请添加例或传入 --input 数据.tsv".into());
        }
        for (n, r) in spec.examples.iter().enumerate() {
            consume(n + 1, r)?;
        }
        return Ok(());
    };
    let input: Box<dyn BufRead> = if p == "-" {
        Box::new(io::BufReader::new(io::stdin()))
    } else {
        Box::new(io::BufReader::new(
            fs::File::open(p).map_err(|e| format!("数据文件 {p} 无法打开，{e}"))?,
        ))
    };
    let mut lines = input.lines();
    let h = lines
        .next()
        .ok_or("数据文件为空")?
        .map_err(|e| e.to_string())?;
    let want = spec
        .fields
        .iter()
        .map(|f| f.name.as_str())
        .collect::<Vec<_>>()
        .join("\t");
    if h.trim_start_matches('\u{feff}') != want {
        return Err(format!("TSV 表头或顺序不符，应为 {want}"));
    }
    let mut seq = 0;
    let mut row = Vec::with_capacity(spec.fields.len());
    for (number, line) in lines.enumerate() {
        let line = line.map_err(|e| e.to_string())?;
        if line.is_empty() {
            continue;
        }
        row.clear();
        let mut cols = line.split('\t');
        for f in &spec.fields {
            let v = cols
                .next()
                .ok_or_else(|| format!("TSV 第 {} 行列数不符", number + 2))?;
            let x = f
                .domain
                .parse(v, &spec.texts)
                .ok_or_else(|| format!("TSV 第 {} 行的「{}」不在声明范围内", number + 2, f.name))?;
            row.push(x);
        }
        if cols.next().is_some() {
            return Err(format!("TSV 第 {} 行列数不符", number + 2));
        }
        seq += 1;
        consume(seq, &row)?;
    }
    if seq == 0 {
        return Err("数据文件只有表头，缺少事件".into());
    }
    Ok(())
}

// U4 generated and interpreted programs share the exact same event decoder
// and renderer as ordinary U programs, without creating a second series.
pub fn drive_fold<F>(spec: &Spec, opt: &Opt, mut step: F) -> Result<i32, String>
where
    F: FnMut(&[i64]) -> Result<Frame, String>,
{
    if opt.policy.is_some()
        || opt.advice.is_some()
        || opt.profile.is_some()
        || opt.audit_every.is_some()
        || !opt.paths.is_empty()
    {
        return Err("逐项执行支持 --base、--input、--trace、--stats".into());
    }
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    let ctx = Cache::new(&[], &spec.texts);
    let numeric = Numeric::new(spec);
    let mut answer = String::new();
    let mut counts = [0usize; 3];
    if opt.trace {
        eprintln!("发心 · {} · {} · {}", spec.name, spec.revision, spec.intent)
    }
    for_rows(spec, opt, |seq, row| {
        let f = step(row).map_err(|e| format!("事件 {seq} 已中止，{e}"))?;
        let id = if f.status == 0 {
            0
        } else if f.status < 0 {
            1
        } else {
            2
        };
        counts[id] += 1;
        if let Some(n) = &numeric {
            n.line(&mut answer, &f, seq)?
        } else {
            answer = render(spec, &ctx, &f, seq)?
        }
        if opt.trace {
            eprintln!(
                "反身 #{seq} · {}",
                ["兑现", "止并清除", "未通过，回滚并清除"][id]
            )
        }
        writeln!(stdout, "{answer}").map_err(|e| e.to_string())?;
        if opt.input.as_deref() == Some("-") {
            stdout.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    stdout.flush().map_err(|e| e.to_string())?;
    if opt.stats || opt.trace {
        eprintln!(
            "汇总 · 兑现 {} · 止 {} · 未通过 {}",
            counts[0], counts[1], counts[2]
        );
    }
    Ok(if counts[2] == 0 { 0 } else { 3 })
}

pub fn drive<F>(spec: &Spec, opt: &Opt, docs: &[String], mut step: F) -> Result<i32, String>
where
    F: FnMut(&mut Cache<'_>, &[i64], usize) -> Result<Frame, String>,
{
    let mut ctx = Cache::new(docs, &spec.texts);
    ctx.bind(spec, opt)?;
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    let printer = Numeric::new(spec);
    let mut answer = String::with_capacity(256);
    let mut counts = [0usize; 3];
    let mut previous: Option<Vec<i64>> = None;
    if opt.trace {
        eprintln!("发心 · {} · {} · {}", spec.name, spec.revision, spec.intent);
    }
    for_rows(spec, opt, |seq, row| {
        let before = ctx.snapshot();
        let prior = if opt.trace {
            ctx.pool.as_ref().map(|d| (d.route(), d.counts))
        } else {
            None
        };
        let frame = step(&mut ctx, row, seq).map_err(|e| format!("事件 {seq} 已中止，{e}"))?;
        if let Some(layout) = &printer {
            layout.line(&mut answer, &frame, seq)?
        } else {
            answer = render(spec, &ctx, &frame, seq)?
        }
        let bucket = if frame.status == 0 {
            0
        } else if frame.status < 0 {
            1
        } else {
            2
        };
        counts[bucket] += 1;
        if opt.trace {
            if let (Some(d), Some((old, was))) = (&ctx.pool, prior) {
                let m = d.counts;
                if bucket == 0 {
                    let why = if m.decisions > was.decisions {
                        "由界限或部分数据直接判定"
                    } else if m.fallbacks > was.fallbacks {
                        "校验不一致，停用派生知识"
                    } else if m.promotions > was.promotions {
                        "建立索引并复核"
                    } else if m.releases > was.releases {
                        "阈值已稳定，释放索引并复核"
                    } else if m.indexed > was.indexed {
                        "按索引查询"
                    } else if m.hits > was.hits {
                        "复用上次聚合"
                    } else {
                        "从已提交的集合重算"
                    };
                    eprintln!(
                        "集合 #{seq} · {old} → {} · {why} · 全扫描及校验访问 {} 项 · 提交 {} 处",
                        d.route(),
                        m.visits - was.visits,
                        m.writes - was.writes
                    );
                } else if m.early > was.early {
                    eprintln!("集合 #{seq} · 已证超额，未提交，已清理派生知识");
                } else {
                    eprintln!("集合 #{seq} · 未提交，已清理派生知识");
                }
            }
            let change = if bucket != 0 {
                "不披露".into()
            } else if let Some(old) = &previous {
                let names = spec
                    .fields
                    .iter()
                    .enumerate()
                    .filter_map(|(i, f)| (old[i] != row[i]).then_some(f.name.as_str()))
                    .collect::<Vec<_>>();
                if names.is_empty() {
                    "无".into()
                } else {
                    names.join("、")
                }
            } else {
                "首次或边界后重验".to_owned()
            };
            previous = (bucket == 0).then(|| row.to_vec());
            let result = ["兑现", "止", "未通过"][bucket];
            if spec.series.is_some() && !spec.documents {
                eprintln!("反身 #{seq} · 输入变化 {change} · {result}");
            } else {
                eprintln!(
                    "反身 #{seq} · 输入变化 {change} · 扫描 {} · 复用 {} · 清除 {} · {result}",
                    ctx.scans - before.0,
                    ctx.hits - before.1,
                    ctx.resets - before.2,
                );
            }
        }
        writeln!(stdout, "{answer}").map_err(|e| e.to_string())?;
        if opt.input.as_deref() == Some("-") {
            stdout.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    stdout.flush().map_err(|e| e.to_string())?;
    if opt.stats || opt.trace {
        if spec.series.is_some() && !spec.documents {
            eprintln!(
                "汇总 · 兑现 {} · 止 {} · 未通过 {}",
                counts[0], counts[1], counts[2]
            );
        } else {
            eprintln!(
                "汇总 · 兑现 {} · 止 {} · 未通过 {} · 扫描 {} · 复用 {} · 清除 {}",
                counts[0], counts[1], counts[2], ctx.scans, ctx.hits, ctx.resets
            );
        }
        if let Some(pool) = ctx.pool.as_ref() {
            eprintln!("{}", pool.counts.display());
        }
    }
    Ok(if counts[2] == 0 { 0 } else { 3 })
}
