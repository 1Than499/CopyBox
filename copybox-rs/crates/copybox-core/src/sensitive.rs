use std::borrow::Cow;
use std::sync::OnceLock;

use regex::{Captures, Regex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensitiveInspection {
    pub is_sensitive: bool,
    pub badge_key: &'static str,
    pub masked_text: String,
}

fn re_private_key() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.+?-----END [A-Z ]*PRIVATE KEY-----")
            .expect("private key regex")
    })
}

fn re_api_key() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:sk-[a-z0-9_\-]{12,}|gh[pousr]_[a-z0-9_]{16,}|github_pat_[a-z0-9_]{16,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z\-_]{25,}|xox[baprs]-[0-9a-zA-Z\-]{10,}|eyJ[a-z0-9_\-]{10,}\.eyJ[a-z0-9_\-]{10,}\.[a-z0-9_\-]{8,})\b",
        )
        .expect("api key regex")
    })
}

fn re_bearer() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(Bearer\s+)([a-zA-Z0-9\-._~+/]{12,}=*)").expect("bearer regex")
    })
}

fn re_password_kv() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?i)((?:"|')?\b(?:password|passwd|pwd|secret|api_key|apikey|access_key|secret_key|private_key|auth_token|access_token|client_secret)\b(?:"|')?\s*[:=]\s*(?:"|')?|(?:密码|口令|密钥)\s*[：:=]\s*)([^\s'",;}\]\r\n]{4,})"#,
        )
        .expect("password kv regex")
    })
}

fn re_conn_secret() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(\b(?:mongodb(?:\+srv)?|postgres(?:ql)?|mysql|redis|mssql|amqp)://[^:\s/@]*:)([^@\s]+)(@)")
            .expect("conn secret regex")
    })
}

fn re_id_card() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"[1-9]\d{5}(?:19|20)\d{2}(?:0[1-9]|1[0-2])(?:0[1-9]|[12]\d|3[01])\d{3}[\dXx]")
            .expect("id card regex")
    })
}

fn re_bank_card() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:[3-6]\d{3}[\s\-]\d{4}[\s\-]\d{4}[\s\-]\d{4}(?:[\s\-]?\d{1,3})?|[3-6]\d{15,18})")
            .expect("bank card regex")
    })
}

fn re_phone() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"1[3-9]\d{9}").expect("phone regex"))
}

fn has_digit_boundary(haystack: &str, start: usize, end: usize) -> bool {
    let prev_is_digit = haystack[..start]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_digit());
    let next_is_digit = haystack[end..]
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit());
    !prev_is_digit && !next_is_digit
}

fn replace_with_digit_boundary<'a, F>(input: &'a str, re: &Regex, mut replacer: F) -> (bool, Cow<'a, str>)
where
    F: FnMut(&str) -> String,
{
    let mut out: Option<String> = None;
    let mut last = 0;
    for m in re.find_iter(input) {
        if has_digit_boundary(input, m.start(), m.end()) {
            let buf = out.get_or_insert_with(|| String::with_capacity(input.len()));
            buf.push_str(&input[last..m.start()]);
            buf.push_str(&replacer(m.as_str()));
            last = m.end();
        }
    }
    match out {
        Some(mut buf) => {
            buf.push_str(&input[last..]);
            (true, Cow::Owned(buf))
        }
        None => (false, Cow::Borrowed(input)),
    }
}

fn mask_token_middle(token: &str, keep_start: usize, keep_end: usize) -> String {
    let chars: Vec<char> = token.chars().collect();
    if chars.is_empty() {
        return "••••••".to_string();
    }
    if chars.len() <= keep_start + keep_end + 2 {
        let s = (chars.len() / 3).min(2);
        let head: String = chars[..s].iter().collect();
        return format!("{head}••••••");
    }
    let head: String = chars[..keep_start].iter().collect();
    let tail: String = chars[chars.len() - keep_end..].iter().collect();
    format!("{head}••••••••{tail}")
}

fn mask_password_value(val: &str) -> String {
    let chars: Vec<char> = val.chars().collect();
    if chars.is_empty() {
        return "••••••••".to_string();
    }
    if chars.len() <= 4 {
        return "••••••".to_string();
    }
    format!("{}••••••{}", chars[0], chars[chars.len() - 1])
}

pub fn inspect_and_mask(input: &str) -> SensitiveInspection {
    inspect_if_sensitive(input).unwrap_or_else(|| SensitiveInspection {
        is_sensitive: false,
        badge_key: "",
        masked_text: input.to_string(),
    })
}

/// Zero-allocation fast boolean check for auto-rules / burn-after-reading.
pub fn contains_sensitive_data(input: &str) -> bool {
    if input.trim().is_empty() {
        return false;
    }
    if re_private_key().is_match(input)
        || re_api_key().is_match(input)
        || re_bearer().is_match(input)
        || re_password_kv().is_match(input)
        || re_conn_secret().is_match(input)
    {
        return true;
    }
    for re in [re_id_card(), re_bank_card(), re_phone()] {
        for m in re.find_iter(input) {
            if has_digit_boundary(input, m.start(), m.end()) {
                return true;
            }
        }
    }
    false
}

/// Fast-path inspection for card rendering: returns `None` with ZERO `String` allocations
/// when no sensitive pattern matches, and uses single-pass `replace_all` to avoid scanning twice!
pub fn inspect_if_sensitive(input: &str) -> Option<SensitiveInspection> {
    if input.trim().is_empty() {
        return None;
    }
    let mut text: Cow<'_, str> = Cow::Borrowed(input);
    let mut detected = false;
    let mut badge_key: &'static str = "";

    if let Cow::Owned(replaced) = re_private_key().replace_all(
        &text,
        "-----BEGIN PRIVATE KEY-----\n••••••••••••••••••••••••••••••••\n-----END PRIVATE KEY-----",
    ) {
        detected = true;
        badge_key = "MaskTagSecret";
        text = Cow::Owned(replaced);
    }
    if let Cow::Owned(replaced) =
        re_api_key().replace_all(&text, |c: &Captures| mask_token_middle(&c[0], 5, 4))
    {
        detected = true;
        if badge_key.is_empty() {
            badge_key = "MaskTagApiKey";
        }
        text = Cow::Owned(replaced);
    }
    if let Cow::Owned(replaced) = re_bearer().replace_all(&text, |c: &Captures| {
        format!("{}{}", &c[1], mask_token_middle(&c[2], 5, 4))
    }) {
        detected = true;
        if badge_key.is_empty() {
            badge_key = "MaskTagApiKey";
        }
        text = Cow::Owned(replaced);
    }
    if let Cow::Owned(replaced) = re_password_kv().replace_all(&text, |c: &Captures| {
        format!("{}{}", &c[1], mask_password_value(&c[2]))
    }) {
        detected = true;
        if badge_key.is_empty() {
            badge_key = "MaskTagPassword";
        }
        text = Cow::Owned(replaced);
    }
    if let Cow::Owned(replaced) = re_conn_secret().replace_all(&text, |c: &Captures| {
        format!("{}••••••••{}", &c[1], &c[3])
    }) {
        detected = true;
        if badge_key.is_empty() {
            badge_key = "MaskTagPassword";
        }
        text = Cow::Owned(replaced);
    }
    let (id_hit, next_id) = replace_with_digit_boundary(&text, re_id_card(), |v| {
        if v.len() == 18 {
            format!("{}••••••••{}", &v[..6], &v[14..18])
        } else {
            mask_token_middle(v, 4, 4)
        }
    });
    if id_hit {
        detected = true;
        if badge_key.is_empty() {
            badge_key = "MaskTagIdCard";
        }
        text = Cow::Owned(next_id.into_owned());
    }
    let (bank_hit, next_bank) = replace_with_digit_boundary(&text, re_bank_card(), |v| {
        let digits: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 16 {
            format!("{} •••• •••• {}", &digits[..4], &digits[digits.len() - 4..])
        } else {
            mask_token_middle(v, 4, 4)
        }
    });
    if bank_hit {
        detected = true;
        if badge_key.is_empty() {
            badge_key = "MaskTagBankCard";
        }
        text = Cow::Owned(next_bank.into_owned());
    }
    let (phone_hit, next_phone) = replace_with_digit_boundary(&text, re_phone(), |v| {
        if v.len() == 11 {
            format!("{}••••{}", &v[..3], &v[7..11])
        } else {
            mask_token_middle(v, 3, 3)
        }
    });
    if phone_hit {
        detected = true;
        if badge_key.is_empty() {
            badge_key = "MaskTagPhone";
        }
        text = Cow::Owned(next_phone.into_owned());
    }
    if detected {
        Some(SensitiveInspection {
            is_sensitive: true,
            badge_key,
            masked_text: text.into_owned(),
        })
    } else {
        None
    }
}
