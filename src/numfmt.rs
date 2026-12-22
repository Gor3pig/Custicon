pub fn is_py_space(character: char) -> bool {
    character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
}

pub fn py_strip(text: &str) -> &str {
    text.trim_matches(is_py_space)
}

pub fn py_split_whitespace(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_py_space).filter(|part| !part.is_empty())
}

pub fn format_g10(value: f64) -> String {
    format_g(value, 10)
}

pub fn format_g(value: f64, digits: usize) -> String {
    let last = digits.saturating_sub(1);
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    let scientific = format!("{value:.last$e}");
    let Some((mantissa, exponent_text)) = scientific.split_once('e') else {
        return scientific;
    };
    let Ok(exponent) = exponent_text.parse::<i32>() else {
        return scientific;
    };
    let precision = i32::try_from(last).unwrap_or(i32::MAX);
    if !(-4..=precision).contains(&exponent) {
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{}e{sign}{:02}", trim_fraction(mantissa), exponent.abs());
    }
    let decimals = usize::try_from(precision - exponent).unwrap_or(0);
    trim_fraction(&format!("{value:.decimals$}")).to_owned()
}

fn trim_fraction(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

pub fn parse_py_float(text: &str) -> Option<f64> {
    let stripped = py_strip(text);
    if stripped.contains('_') {
        let characters: Vec<char> = stripped.chars().collect();
        for (index, character) in characters.iter().enumerate() {
            if *character != '_' {
                continue;
            }
            let before = index.checked_sub(1).and_then(|i| characters.get(i));
            let after = characters.get(index + 1);
            if !matches!((before, after), (Some(b), Some(a)) if b.is_ascii_digit() && a.is_ascii_digit())
            {
                return None;
            }
        }
        return stripped.replace('_', "").parse().ok();
    }
    stripped.parse().ok()
}

pub fn python_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut result = String::new();
    result.push(quote);
    for character in text.chars() {
        match character {
            '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            other if other == quote => {
                result.push('\\');
                result.push(other);
            }
            other if other.is_control() => {
                let code = u32::from(other);
                if code <= 0xff {
                    result.push_str(&format!("\\x{code:02x}"));
                } else {
                    result.push_str(&format!("\\u{code:04x}"));
                }
            }
            other => result.push(other),
        }
    }
    result.push(quote);
    result
}
