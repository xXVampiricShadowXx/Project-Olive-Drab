// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text: times as the engine writes them, numbers as a web page writes
//! them, and escaping for HTML.

/// Text made safe to put in HTML, in an element or an attribute.
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// A number the way a web page writes one: `3`, not `3.0`.
pub fn num(x: f64) -> String {
    if x == 0.0 {
        "0".to_string()
    } else if x.is_nan() {
        "NaN".to_string()
    } else if x.is_infinite() {
        if x > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
    } else {
        format!("{x}")
    }
}

/// A number to `places` decimals.
pub fn fixed(x: f64, places: usize) -> String {
    // No "-0.0".
    let x = if x == 0.0 { 0.0 } else { x };
    format!("{x:.places$}")
}

/// `n` rounded down, with zeros in front up to `width` digits.
pub fn pad(n: f64, width: usize) -> String {
    format!("{:0>width$}", num(n.floor()))
}

/// The nearest whole number, halves rounded up.
pub fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// A moment as the engine writes it, from seconds since 00:00 on Day 1:
/// `D1 08:30`, or `D1 08:30:15` when there are seconds.
pub fn stamp(t: f64) -> String {
    let s = round(t);
    let day = (s / 86_400.0).floor() + 1.0;
    let r = s % 86_400.0;
    let sec = r % 60.0;
    let mut out = format!(
        "D{} {}:{}",
        num(day),
        pad(r / 3600.0, 2),
        pad(r / 60.0 % 60.0, 2)
    );
    if sec != 0.0 && !sec.is_nan() {
        out.push(':');
        out.push_str(&pad(sec, 2));
    }
    out
}

/// A time such as `D1 08:30` without its day: `08:30`.
pub fn undated(time: &str) -> &str {
    if let Some(rest) = time.strip_prefix('D') {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with(' ') {
            return &rest[digits + 1..];
        }
    }
    time
}

/// A moment's time of day: `08:30`.
pub fn clock(t: f64) -> String {
    undated(&stamp(t)).to_string()
}

/// The text with its first letter a capital.
pub fn cap(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The text's length as a web page counts it, in UTF-16 units.
pub fn width(text: &str) -> usize {
    text.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_the_engine_writes_them() {
        assert_eq!(stamp(8.0 * 3600.0), "D1 08:00");
        assert_eq!(stamp(8.0 * 3600.0 + 30.0 * 60.0 + 15.0), "D1 08:30:15");
        assert_eq!(stamp(86_400.0 + 59.6), "D2 00:01");
        assert_eq!(stamp(3599.5), "D1 01:00");
        assert_eq!(clock(22.0 * 3600.0), "22:00");
        assert_eq!(undated("D12 07:05:09"), "07:05:09");
        assert_eq!(undated("Day 1"), "Day 1");
        assert_eq!(undated("D 1"), "D 1");
    }

    #[test]
    fn numbers_read_as_a_web_page_writes_them() {
        assert_eq!(num(3.0), "3");
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(2.5), "2.5");
        assert_eq!(num(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(fixed(1234.56, 1), "1234.6");
        assert_eq!(fixed(-0.0, 1), "0.0");
        assert_eq!(fixed(-0.04, 1), "-0.0");
        assert_eq!(pad(7.9, 2), "07");
        assert_eq!(pad(1234.0, 4), "1234");
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
    }

    #[test]
    fn text_is_escaped_and_capitalised() {
        assert_eq!(
            esc(r#"<a href="x">Tom & Jerry's</a>"#),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; Jerry&#39;s&lt;/a&gt;"
        );
        assert_eq!(cap("pressured"), "Pressured");
        assert_eq!(cap("ł"), "Ł");
        assert_eq!(cap(""), "");
        assert_eq!(width("Wileńska"), 8);
        assert_eq!(width("😀"), 2);
    }
}
