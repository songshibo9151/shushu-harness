//! Input: one unmodified completion via stdin. Only speak a validated notification.
use std::io::{self, Read};
fn field<'a>(rest: &mut &'a str, name: &str) -> Option<&'a str> {
    let start = rest.trim_start().strip_prefix(&format!("<{name}>"))?;
    let (value, tail) = start.split_once(&format!("</{name}>"))?;
    *rest = tail;
    let value = value.trim();
    (!value.is_empty() && !value.contains(['<', '>'])).then_some(value)
}
fn notification(text: &str) -> Option<String> {
    let (before, body) = text.trim().split_once("<heartbeat>")?;
    if ["<heartbeat", "<decision", "<automation_id"]
        .iter()
        .any(|s| before.contains(s))
    {
        return None;
    }
    let mut rest = body.strip_suffix("</heartbeat>")?;
    let id = field(&mut rest, "automation_id")?;
    if id.len() > 160
        || id.chars().any(char::is_whitespace)
        || field(&mut rest, "decision")? != "NOTIFY"
    {
        return None;
    }
    let msg = field(&mut rest, "message")?;
    if !rest.trim().is_empty()
        || msg.chars().count() > 500
        || msg.contains("```")
        || msg.contains("DONT_NOTIFY")
    {
        return None;
    }
    Some(
        msg.replace('`', "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    )
}
fn main() {
    let mut input = String::new();
    if io::stdin().take(65537).read_to_string(&mut input).is_ok()
        && input.len() <= 65536
        && let Some(text) = notification(&input)
    {
        print!("{text}")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const GOOD: &str = "<heartbeat>\n<automation_id>cloud-01</automation_id>\n<decision>NOTIFY</decision>\n<message>进度 12/13，需检查挂载。</message>\n</heartbeat>";
    #[test]
    fn notice_only() {
        assert_eq!(
            notification(&format!("说明\n{GOOD}")).as_deref(),
            Some("进度 12/13，需检查挂载。")
        );
    }
    #[test]
    fn silent_or_unclear() {
        for invalid in [
            GOOD.replace("NOTIFY", "DONT_NOTIFY"),
            GOOD.replace("NOTIFY", "UNKNOWN"),
            GOOD.repeat(2),
            GOOD.replace("<message>", "<decision>NOTIFY</decision><message>"),
            GOOD.replace("</heartbeat>", ""),
            GOOD.replace("12/13", "<script>"),
            format!("{GOOD}更多"),
            "普通对话".into(),
        ] {
            assert_eq!(notification(&invalid), None);
        }
    }
}
