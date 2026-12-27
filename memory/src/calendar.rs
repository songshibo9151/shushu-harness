//! Civil dates use the host's calendar, never a substring of a UTC timestamp.
//! We pass indices only after the host has built an authorized projection.
use crate::contract::{Result, epoch, s};
use regex::Regex;
use serde_json::{Value as V, json};
use std::sync::LazyLock;
use time::{Date, Duration, Month};

static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:(\d{4})(?:年|[-/]))?(\d{1,2})(月|[-/])(\d{1,2})(?:[日号])?").unwrap()
});

fn date(y: i32, m: u8, d: u8) -> Result<Date> {
    if y <= 0 {
        return Err("invalid calendar year");
    }
    Date::from_calendar_date(
        y,
        Month::try_from(m).map_err(|_| "invalid calendar month")?,
        d,
    )
    .map_err(|_| "invalid calendar day")
}
fn add(d: Date, days: i64) -> Result<Date> {
    d.checked_add(Duration::days(days))
        .ok_or("calendar overflow")
}
pub fn scope(args: &V) -> Result<V> {
    let q = args["query"].as_str().ok_or("missing query")?;
    let today = date(
        args["year"]
            .as_i64()
            .and_then(|i| i.try_into().ok())
            .ok_or("year")?,
        args["month"]
            .as_u64()
            .and_then(|i| i.try_into().ok())
            .ok_or("month")?,
        args["day"]
            .as_u64()
            .and_then(|i| i.try_into().ok())
            .ok_or("day")?,
    )?;
    let mut explicit = None;
    for m in DATE.captures_iter(q) {
        let pat = m.get(0).unwrap();
        let no_year = m.get(1).is_none();
        if no_year && &m[3] != "月"
            || q[..pat.start()].ends_with(|c: char| c.is_ascii_digit())
            || q[pat.end()..].starts_with(|c: char| c.is_ascii_digit())
        {
            continue;
        }
        let year = if no_year {
            today.year()
        } else {
            m[1].parse().map_err(|_| "year")?
        };
        let month = m[2].parse().map_err(|_| "month")?;
        let day = m[4].parse().map_err(|_| "day")?;
        let mut d = date(year, month, day)?;
        if no_year && d > today {
            d = date(year - 1, month, day)?;
        }
        if explicit.is_some_and(|f| f != d) {
            return Err("multiple calendar days");
        }
        explicit = Some(d);
    }
    relative(q, explicit, today)
}
fn relative(q: &str, explicit: Option<Date>, today: Date) -> Result<V> {
    let has = |terms: &[&str]| terms.iter().any(|t| q.contains(t));
    let week = has(&["上周", "上星期", "上个星期", "上一周"]);
    let before = has(&["前天"]);
    let yesterday = has(&["昨天", "昨日", "昨晚"]);
    let current = has(&["今天", "今日", "当天"]);
    let recent = has(&[
        "这几天",
        "最近几天",
        "近几天",
        "前几天",
        "近一周",
        "近七天",
        "近7天",
    ]);
    if [week, before, yesterday, current, recent, explicit.is_some()]
        .into_iter()
        .filter(|yes| *yes)
        .count()
        > 1
    {
        return Err("conflicting calendar scopes");
    }
    let (kind, label, first, n) = if let Some(d) = explicit {
        ("calendar_day", d.to_string(), d, 1)
    } else if week {
        (
            "last_week",
            "上周".into(),
            add(
                today,
                -7 - i64::from(today.weekday().number_days_from_monday()),
            )?,
            7,
        )
    } else if before {
        ("day_before_yesterday", "前天".into(), add(today, -2)?, 1)
    } else if yesterday {
        ("yesterday", "昨天".into(), add(today, -1)?, 1)
    } else if current {
        ("today", "今天".into(), today, 1)
    } else if recent {
        ("recent_days", "最近七天".into(), add(today, -6)?, 7)
    } else {
        return Ok(json!({}));
    };
    Ok(
        json!({"kind":kind, "label":label, "first":first.to_string(),"until":add(first,n)?.to_string()}),
    )
}

/// Sort by evidence overlap and then recency. Never consider a future or unparseable event.
pub fn window(v: &V) -> Result<V> {
    let timestamp = |key: &str| epoch(s(&v[key])).ok_or("invalid window time");
    let end = timestamp("as_of")?.min(if v["end"].is_null() {
        i64::MAX
    } else {
        timestamp("end")? - 1
    });
    let start = if v["start"].is_null() {
        i64::MIN
    } else {
        timestamp("start")?
    };
    let limit = v["limit"].as_u64().ok_or("bad limit")?.min(200) as usize;
    let loose = v["allow_zero"].as_bool().ok_or("bad match policy")?;
    let words = v["terms"].as_array().ok_or("terms")?;
    let rows = v["rows"].as_array().ok_or("rows")?;
    if words.len() > 1600 || rows.len() > 4096 {
        return Err("window bound");
    }
    let mut selected = vec![];
    for (i, r) in rows.iter().enumerate() {
        let Some(at) = r[0].as_i64() else { continue };
        if at == i64::MIN || at < start || at > end {
            continue;
        }
        let txt = s(&r[1]);
        let hits = words
            .iter()
            .filter(|w| !s(w).is_empty() && crate::contains(txt, s(w)))
            .count();
        if hits > 0 || loose {
            selected.push((std::cmp::Reverse(hits), std::cmp::Reverse(at), i));
        }
    }
    selected.sort_unstable();
    Ok(json!(
        selected
            .into_iter()
            .take(limit)
            .map(|(_, _, i)| i)
            .collect::<Vec<_>>()
    ))
}
