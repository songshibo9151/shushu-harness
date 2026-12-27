//! Harness on-disk compatibility: UTF-8, sorted Python JSON fingerprint, UTC epochs.
use regex::Regex;
use serde::Serialize;
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
use time::{Date, Month};

pub type Result<T> = std::result::Result<T, &'static str>;
pub fn s(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn norm(v: &V, n: usize) -> String {
    s(v).split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(n)
        .collect()
}
pub fn hash(b: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(b))
}
struct Spaced;
impl serde_json::ser::Formatter for Spaced {
    fn begin_array_value<W: std::io::Write + ?Sized>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_key<W: std::io::Write + ?Sized>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_value<W: std::io::Write + ?Sized>(&mut self, w: &mut W) -> std::io::Result<()> {
        w.write_all(b": ")
    }
}
pub fn canonical(value: &V) -> String {
    let mut bytes = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut bytes, Spaced);
    value.serialize(&mut ser).expect("json value");
    String::from_utf8(bytes).expect("UTF-8")
}
pub fn revision(row: &V) -> String {
    hash(
        json!([
            row["candidate_id"],
            row["title"],
            row["summary"],
            row["status"],
            row["fingerprint"],
            row["updated_at"],
            row["last_action"]
        ])
        .to_string(),
    )
}
pub fn now_us() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1000) as i64
}
static ISO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
r"^([0-9]{4})-([0-9]{2})-([0-9]{2})(?:[T ]([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]{1,9}))?)?(?:Z|([+-])([0-9]{2}):?([0-9]{2}))?)?$").unwrap()
});
pub fn epoch(text: &str) -> Option<i64> {
    let cap = ISO.captures(text)?;
    let num = |i| cap.get(i).map_or(Some(0u8), |g| g.as_str().parse().ok());
    let year = cap[1].parse::<i32>().ok()?;
    if year == 0 {
        return None;
    }
    let day = Date::from_calendar_date(year, Month::try_from(num(2)?).ok()?, num(3)?).ok()?;
    let frac = cap.get(7).map_or("", |g| g.as_str());
    let micros = format!("{frac:0<6}")[..6].parse::<u32>().ok()?;
    let dt = day.with_hms_micro(num(4)?, num(5)?, num(6)?, micros).ok()?;
    if num(9)? > 23 || num(10)? > 59 {
        return None;
    }
    let sign = if cap.get(8).is_some_and(|g| g.as_str() == "-") {
        -1
    } else {
        1
    };
    let delta = sign * (i64::from(num(9)?) * 60 + i64::from(num(10)?)) * 60_000_000;
    Some((dt.assume_utc().unix_timestamp_nanos() / 1000) as i64 - delta)
}
pub fn date_or(v: &V, default: i64) -> Option<i64> {
    match v {
        V::Null => Some(default),
        V::String(t) if t.is_empty() => Some(default),
        V::String(t) => epoch(t),
        _ => None,
    }
}
