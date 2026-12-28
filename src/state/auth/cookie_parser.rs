#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NormalizedCookie {
    pub header: String,
    pub csrf_token: String,
    pub pinterest_sess: String,
}

pub fn normalize_username_input(raw: &str) -> std::result::Result<Option<String>, String> {
    let cleaned = raw.trim().trim_start_matches('@').trim();
    if cleaned.is_empty() {
        return Ok(None);
    }
    if cleaned.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Username не должен содержать пробелы или переводы строк.".into());
    }
    Ok(Some(cleaned.to_string()))
}

fn has_forbidden_control_chars(s: &str) -> bool {
    s.chars()
        .any(|c| c == '\0' || c == '\r' || c == '\n' || c.is_control())
}

fn is_valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && !name
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '=' | ';'))
}

fn upsert_cookie_pair(
    pairs: &mut Vec<(String, String)>,
    raw_name: &str,
    raw_value: &str,
) -> std::result::Result<(), String> {
    let name = raw_name.trim();
    let value = raw_value.trim();
    if name.is_empty() {
        return Ok(());
    }
    if has_forbidden_control_chars(name) || has_forbidden_control_chars(value) {
        return Err("Cookie содержит недопустимые переводы строк или управляющие символы.".into());
    }
    if !is_valid_cookie_name(name) {
        return Err(format!("Некорректное имя cookie: «{}».", name));
    }
    if let Some(existing) = pairs.iter_mut().find(|(k, _)| k == name) {
        existing.1 = value.to_string();
    } else {
        pairs.push((name.to_string(), value.to_string()));
    }
    Ok(())
}

fn strip_matching_quotes(s: &str) -> &str {
    let trimmed = s.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn strip_cookie_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("cookie:") {
        trimmed[7..].trim()
    } else if let Some(rest) = lower.strip_prefix("cookie") {
        if rest.starts_with(['\n', '\r', '\t']) {
            trimmed[6..].trim()
        } else {
            trimmed
        }
    } else {
        trimmed
    }
}

fn parse_cookie_header_pairs(
    raw: &str,
    pairs: &mut Vec<(String, String)>,
) -> std::result::Result<(), String> {
    let cleaned = strip_matching_quotes(strip_cookie_prefix(raw));
    if cleaned.is_empty() {
        return Ok(());
    }
    if has_forbidden_control_chars(cleaned) {
        return Err("Cookie содержит недопустимые переводы строк или управляющие символы.".into());
    }

    for part in cleaned.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        upsert_cookie_pair(pairs, name, value)?;
    }
    Ok(())
}

fn collect_cookies_from_json_array(
    arr: &[serde_json::Value],
    pairs: &mut Vec<(String, String)>,
) -> std::result::Result<(), String> {
    let has_pinterest_domain = arr.iter().any(|item| {
        item.get("domain")
            .and_then(|d| d.as_str())
            .is_some_and(|d| d.to_ascii_lowercase().contains("pinterest"))
    });

    for item in arr {
        if has_pinterest_domain {
            if let Some(domain) = item.get("domain").and_then(|d| d.as_str()) {
                if !domain.trim().is_empty() && !domain.to_ascii_lowercase().contains("pinterest")
                {
                    continue;
                }
            }
        }
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(value) = item.get("value").and_then(|v| v.as_str()) else {
            continue;
        };
        upsert_cookie_pair(pairs, name, value)?;
    }
    Ok(())
}

fn parse_json_cookie_pairs(
    trimmed: &str,
    pairs: &mut Vec<(String, String)>,
) -> std::result::Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|_| "Некорректный JSON со списком Cookie.".to_string())?;

    if let Some(arr) = value.as_array() {
        return collect_cookies_from_json_array(arr, pairs);
    }

    if let Some(obj) = value.as_object() {
        if let Some(arr) = obj.get("cookies").and_then(|v| v.as_array()) {
            return collect_cookies_from_json_array(arr, pairs);
        }
        if let Some(cookie_str) = obj
            .get("cookie")
            .or_else(|| obj.get("Cookie"))
            .and_then(|v| v.as_str())
        {
            return parse_cookie_header_pairs(cookie_str, pairs);
        }
        for (name, val) in obj {
            if let Some(s) = val.as_str() {
                upsert_cookie_pair(pairs, name, s)?;
            }
        }
        return Ok(());
    }

    Err("Ожидался JSON-массив или объект с Cookie.".into())
}

fn looks_like_curl_command(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower == "curl"
        || lower.starts_with("curl ")
        || lower.starts_with("curl\t")
        || lower.starts_with("curl\n")
        || lower.starts_with("curl\r")
}

fn tokenize_shell_words(input: &str) -> std::result::Result<Vec<String>, String> {
    let mut normalized = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some('\n') => {
                    chars.next();
                    continue;
                }
                Some('\r') => {
                    chars.next();
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    continue;
                }
                _ => {}
            }
        }
        normalized.push(c);
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Quote {
        None,
        Single,
        AnsiC,
        Double,
    }

    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote = Quote::None;
    let mut it = normalized.chars().peekable();

    while let Some(c) = it.next() {
        match quote {
            Quote::None => {
                if c.is_whitespace() {
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                } else if c == '\'' {
                    quote = Quote::Single;
                    in_token = true;
                } else if c == '"' {
                    quote = Quote::Double;
                    in_token = true;
                } else if c == '$' && it.peek() == Some(&'\'') {
                    it.next();
                    quote = Quote::AnsiC;
                    in_token = true;
                } else if c == '\\' {
                    in_token = true;
                    if let Some(escaped) = it.next() {
                        current.push(escaped);
                    }
                } else {
                    in_token = true;
                    current.push(c);
                }
            }
            Quote::Single => {
                if c == '\'' {
                    quote = Quote::None;
                } else {
                    current.push(c);
                }
            }
            Quote::AnsiC => {
                if c == '\'' {
                    quote = Quote::None;
                } else if c == '\\' {
                    match it.next() {
                        Some('n') => current.push('\n'),
                        Some('r') => current.push('\r'),
                        Some('t') => current.push('\t'),
                        Some('\\') => current.push('\\'),
                        Some('\'') => current.push('\''),
                        Some('"') => current.push('"'),
                        Some(other) => {
                            current.push('\\');
                            current.push(other);
                        }
                        None => return Err("Незакрытая кавычка в команде cURL.".into()),
                    }
                } else {
                    current.push(c);
                }
            }
            Quote::Double => {
                if c == '"' {
                    quote = Quote::None;
                } else if c == '\\' {
                    match it.peek().copied() {
                        Some(next @ ('"' | '\\' | '$' | '`')) => {
                            it.next();
                            current.push(next);
                        }
                        _ => current.push('\\'),
                    }
                } else {
                    current.push(c);
                }
            }
        }
    }

    if quote != Quote::None {
        return Err("Незакрытая кавычка в команде cURL.".into());
    }
    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

fn extract_cookie_header_value(header_line: &str) -> Option<&str> {
    let (name, value) = header_line.split_once(':')?;
    name.trim()
        .eq_ignore_ascii_case("cookie")
        .then_some(value.trim())
}

fn parse_curl_cookie_pairs(
    trimmed: &str,
    pairs: &mut Vec<(String, String)>,
) -> std::result::Result<(), String> {
    let tokens = tokenize_shell_words(trimmed)?;
    let mut found_cookie_arg = false;
    let mut idx = 0usize;
    while idx < tokens.len() {
        let tok = &tokens[idx];
        if tok == "-H" || tok == "--header" {
            if let Some(header_val) = tokens.get(idx + 1) {
                if let Some(cookie_val) = extract_cookie_header_value(header_val) {
                    found_cookie_arg = true;
                    parse_cookie_header_pairs(cookie_val, pairs)?;
                }
                idx += 2;
                continue;
            }
        } else if let Some(header_val) = tok.strip_prefix("--header=") {
            if let Some(cookie_val) = extract_cookie_header_value(header_val) {
                found_cookie_arg = true;
                parse_cookie_header_pairs(cookie_val, pairs)?;
            }
        } else if tok == "-b" || tok == "--cookie" {
            if let Some(cookie_val) = tokens.get(idx + 1) {
                found_cookie_arg = true;
                parse_cookie_header_pairs(cookie_val, pairs)?;
                idx += 2;
                continue;
            }
        } else if let Some(cookie_val) = tok.strip_prefix("--cookie=") {
            found_cookie_arg = true;
            parse_cookie_header_pairs(cookie_val, pairs)?;
        }
        idx += 1;
    }

    if !found_cookie_arg {
        return Err(
            "В команде cURL не найден заголовок Cookie (-H 'cookie: ...' или -b '...').".into(),
        );
    }
    Ok(())
}

pub fn parse_and_normalize_cookie(raw: &str) -> std::result::Result<NormalizedCookie, String> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("Вставьте строку Cookie, команду cURL или JSON.".into());
    }
    if trimmed.contains('\0') {
        return Err("Cookie содержит недопустимые символы.".into());
    }

    let mut pairs = Vec::new();
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        parse_json_cookie_pairs(trimmed, &mut pairs)?;
    } else if looks_like_curl_command(trimmed) {
        parse_curl_cookie_pairs(trimmed, &mut pairs)?;
    } else {
        parse_cookie_header_pairs(trimmed, &mut pairs)?;
    }

    if pairs.is_empty() {
        return Err("Не удалось извлечь пары name=value из введённых Cookie.".into());
    }

    let csrf_token = pairs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("csrftoken"))
        .map(|(_, v)| v.trim().trim_matches('"').trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "В Cookie отсутствует или пуст обязательный параметр csrftoken.".to_string())?;

    let pinterest_sess = pairs
        .iter()
        .find(|(k, _)| k == "_pinterest_sess")
        .map(|(_, v)| v.trim().trim_matches('"').trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            "В Cookie отсутствует или пуст обязательный параметр _pinterest_sess.".to_string()
        })?;

    let header = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");

    Ok(NormalizedCookie {
        header,
        csrf_token,
        pinterest_sess,
    })
}

pub fn validate_login_credentials(
    username: &str,
    cookie: &str,
) -> std::result::Result<(Option<String>, NormalizedCookie), String> {
    let parsed_user = normalize_username_input(username)?;
    let parsed_cookie = parse_and_normalize_cookie(cookie)?;
    Ok((parsed_user, parsed_cookie))
}
