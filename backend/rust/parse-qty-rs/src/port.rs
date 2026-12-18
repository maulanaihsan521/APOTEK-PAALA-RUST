//! Rust port of `parse_qty` from `app/seed/daily_sales.py`.

#![forbid(unsafe_code)]

/// Space as Python's `re` `\s` sees it on str patterns.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// ASCII value of a Unicode decimal digit (category Nd), as Python's `float()` accepts.
fn dig(c: char) -> Option<char> {
    if c.is_ascii_digit() {
        return Some(c);
    }
    let v = c as u32;
    const STARTS: &[u32] = &[
        0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66, 0xde6,
        0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90,
        0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0,
        0xff10, 0x104a0, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x116c0, 0x16a60, 0x16ac0, 0x1d7ce,
        0x1d7d8, 0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e950,
    ];
    for &s in STARTS {
        if (s..s + 10).contains(&v) {
            return char::from_digit(v - s, 10);
        }
    }
    None
}

/// Consume `digit ('_'? digit)*` at `*i`, appending ASCII digits to `out`; return the count.
fn digits(cs: &[char], i: &mut usize, out: &mut String) -> usize {
    let mut n = 0;
    while *i < cs.len() {
        if let Some(d) = dig(cs[*i]) {
            out.push(d);
            *i += 1;
            n += 1;
        } else if cs[*i] == '_' && n > 0 && *i + 1 < cs.len() && dig(cs[*i + 1]).is_some() {
            *i += 1;
        } else {
            break;
        }
    }
    n
}

/// Whole slice equals `word`, ASCII case-insensitively.
fn word(cs: &[char], word: &str) -> bool {
    cs.len() == word.len()
        && cs
            .iter()
            .zip(word.chars())
            .all(|(&c, w)| c.eq_ignore_ascii_case(&w))
}

/// Port of `parse_qty` (`app/seed/daily_sales.py:45`).
pub fn parse_qty(raw: Option<String>) -> Result<Option<f64>, String> {
    let raw = raw.unwrap_or_default();
    let cs: Vec<char> = raw
        .chars()
        .filter(|c| !py_space(*c))
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    if cs.is_empty() {
        return Ok(None);
    }
    let mut i = 0;
    let mut neg = false;
    if cs[i] == '+' || cs[i] == '-' {
        neg = cs[i] == '-';
        i += 1;
    }
    if word(&cs[i..], "inf") || word(&cs[i..], "infinity") {
        return Ok(Some(if neg {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        }));
    }
    if word(&cs[i..], "nan") {
        return Ok(Some(if neg { -f64::NAN } else { f64::NAN }));
    }
    let mut norm = String::new();
    if neg {
        norm.push('-');
    }
    let intn = digits(&cs, &mut i, &mut norm);
    let mut fracn = 0;
    if i < cs.len() && cs[i] == '.' {
        norm.push('.');
        i += 1;
        fracn = digits(&cs, &mut i, &mut norm);
    }
    if intn == 0 && fracn == 0 {
        return Ok(None);
    }
    if i < cs.len() && (cs[i] == 'e' || cs[i] == 'E') {
        norm.push('e');
        i += 1;
        if i < cs.len() && (cs[i] == '+' || cs[i] == '-') {
            norm.push(cs[i]);
            i += 1;
        }
        if digits(&cs, &mut i, &mut norm) == 0 {
            return Ok(None);
        }
    }
    if i != cs.len() {
        return Ok(None);
    }
    Ok(norm.parse::<f64>().ok())
}

#[cfg(test)]
mod tests {
    use super::parse_qty;

    #[test]
    fn python_semantics() {
        let ok = |s: &str| parse_qty(Some(s.to_string()));
        assert_eq!(ok("0  10"), Ok(Some(10.0)));
        assert_eq!(ok("1,5"), Ok(Some(1.5)));
        assert_eq!(ok("1_000,5"), Ok(Some(1000.5)));
        assert_eq!(ok(".5e2"), Ok(Some(50.0)));
        assert_eq!(ok("5."), Ok(Some(5.0)));
        assert_eq!(ok("\u{661}\u{662}\u{663}"), Ok(Some(123.0)));
        assert_eq!(ok("i10"), Ok(None));
        assert_eq!(ok(""), Ok(None));
        assert_eq!(ok("1__0"), Ok(None));
        assert_eq!(ok("1e400"), Ok(Some(f64::INFINITY)));
        assert_eq!(parse_qty(None), Ok(None));
    }
}
