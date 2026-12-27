#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Id(String),
    Number(u64),
    Text(String),
    Sym(&'static str),
}

pub fn lex(line: &str) -> Result<Vec<(usize, Token)>, String> {
    let mut tokens = Vec::new();
    let mut src = line.chars().peekable();
    let mut pos = 0;
    while let Some(c) = src.next() {
        pos += 1;
        if c.is_whitespace() {
            continue;
        }
        if c == '#' || (c == '/' && src.peek() == Some(&'/')) {
            break;
        }
        let start = pos;
        if tokens.len() >= 384 {
            return Err("单行表达式过长，拆成几个「知」".into());
        }
        let tok = if c.is_alphabetic() || c == '_' {
            let mut name = c.to_string();
            while let Some(c) = src.next_if(|c| c.is_alphanumeric() || *c == '_') {
                name.push(c);
                pos += 1;
            }
            Token::Id(name)
        } else if c.is_ascii_digit() {
            let mut n = c.to_string();
            while let Some(x) = src.next_if(char::is_ascii_digit) {
                n.push(x);
                pos += 1;
            }
            Token::Number(n.parse().map_err(|_| format!("第 {start} 列，整数过大"))?)
        } else if c == '"' || c == '“' {
            let close = if c == '"' { '"' } else { '”' };
            let mut s = String::new();
            loop {
                let Some(x) = src.next() else {
                    return Err(format!("第 {start} 列，字符串没有闭合"));
                };
                pos += 1;
                if x == close {
                    break;
                }
                if x == '\\' {
                    let escaped = src.next().ok_or("转义符不完整")?;
                    pos += 1;
                    s.push(match escaped {
                        '"' => '"',
                        '\\' => '\\',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        '”' => '”',
                        _ => return Err(format!("第 {pos} 列，不支持的转义")),
                    });
                } else {
                    s.push(x);
                }
            }
            Token::Text(s)
        } else {
            let pair = match (c, src.peek().copied()) {
                ('.', Some('.')) => Some(".."),
                ('=', Some('=')) => Some("=="),
                ('!', Some('=')) => Some("!="),
                ('<', Some('=')) => Some("<="),
                ('>', Some('=')) => Some(">="),
                ('&', Some('&')) => Some("&&"),
                ('|', Some('|')) => Some("||"),
                _ => None,
            };
            if let Some(sym) = pair {
                src.next();
                pos += 1;
                Token::Sym(sym)
            } else {
                Token::Sym(match c {
                    '(' | '（' => "(",
                    ')' | '）' => ")",
                    '[' | '【' => "[",
                    ']' | '】' => "]",
                    ',' | '，' => ",",
                    ':' | '：' => ":",
                    '=' | '＝' => "=",
                    '+' => "+",
                    '-' => "-",
                    '*' | '×' => "*",
                    '/' | '÷' => "/",
                    '%' => "%",
                    '!' => "!",
                    '<' => "<",
                    '>' => ">",
                    '≤' => "<=",
                    '≥' => ">=",
                    '≠' => "!=",
                    _ => return Err(format!("第 {start} 列，不支持字符「{c}」")),
                })
            }
        };
        tokens.push((start, tok));
    }
    Ok(tokens)
}
