//! Local, explicit UTF-8 input for 行宽预演.u. Never print source lines.
//! Treat line endings like the formal Python harness's str.splitlines().
#![forbid(unsafe_code)]
use std::io::{self, Write};
use std::path::Path;
use ulang::{runtime::read_doc, stream::MAX_ITEMS};

fn push(out: &mut Vec<u16>, n: u16) -> Result<(), String> {
    if out.len() >= MAX_ITEMS {
        return Err("文稿合计行数超过 16,777,215".into());
    }
    out.push(n);
    Ok(())
}
fn lines(source: &str, out: &mut Vec<u16>) -> Result<(), String> {
    let mut width = 0;
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\n'
            | '\r'
            | '\x0b'
            | '\x0c'
            | '\x1c'..='\x1e'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}' => {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                push(out, width)?;
                width = 0;
            }
            _ => {
                if width == 1023 {
                    return Err(format!(
                        "合并后第 {} 行超过 1023 个 Unicode 码点",
                        out.len() + 1
                    ));
                }
                width += 1;
            }
        }
    }
    if width > 0 {
        push(out, width)?;
    }
    Ok(())
}
fn work() -> Result<(), String> {
    let files: Vec<_> = std::env::args_os().skip(1).collect();
    if files.is_empty() || files.len() > 64 {
        return Err("请传入 1 到 64 个 UTF-8 文件。标准输出仅含逐行的码点数。".to_owned());
    }
    let mut v = Vec::new();
    let mut bytes = 0;
    for (idx, file) in files.iter().enumerate() {
        let doc = read_doc(Path::new(file))
            .map_err(|_| format!("第 {} 卷须为可读的 UTF-8 普通文件，最多 64 MiB", idx + 1))?;
        bytes += doc.len();
        if bytes > 128 * 1024 * 1024 {
            return Err("输入合计超过 128 MiB".into());
        }
        lines(&doc, &mut v)?;
    }
    if v.is_empty() {
        return Err("没有可计算的行".into());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    for n in v {
        writeln!(out, "{n}").map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())
}
fn main() {
    if let Err(e) = work() {
        eprintln!("行宽预演 · {e}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_and_blank_lines() {
        for (text, expected) in [
            ("", vec![]),
            ("\n", vec![0]),
            ("a\n\n", vec![1, 0]),
            (
                "🌙甲e\u{301}\r\n\r乙\u{2028}abc\u{85}z",
                vec![4, 0, 1, 3, 1],
            ),
            ("\x0b\x0c\x1c\x1d\x1e\u{2029}", vec![0; 6]),
        ] {
            let mut v = vec![];
            lines(text, &mut v).unwrap();
            assert_eq!(v, expected);
        }
    }
    #[test]
    fn no_truncation() {
        let mut v = vec![];
        lines(&"甲".repeat(1023), &mut v).unwrap();
        assert_eq!(v, vec![1023]);
        assert!(lines(&"甲".repeat(1024), &mut v).is_err());
    }
}
