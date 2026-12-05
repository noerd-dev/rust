//! Numbers, amounts and dates in the reader's notation (PHP `FormatHelper`,
//! `CurrencyHelper`): `en` writes `1,234.5` and `12/05/2026 2:30 PM`, `de`
//! writes `1.234,5` and `05.12.2026 14:30`.

use serde_json::Value;

use crate::screens::Cx;

/// The decimal and group separator of $locale.
fn symbols(locale: &str) -> (char, char) {
    match locale.split(['-', '_']).next().unwrap_or("en") {
        "de" | "nl" | "it" | "es" | "da" | "pt" | "tr" | "id" => (',', '.'),
        "fr" | "pl" | "cs" | "sv" | "fi" | "nb" | "ru" | "uk" => (',', '\u{202f}'),
        _ => ('.', ','),
    }
}

/// The reader's locale (`en`, `de`).
pub fn locale(cx: &Cx) -> String {
    crate::i18n::locale(&cx.session)
}

fn group(digits: &str, separator: char) -> String {
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(separator);
        }
        grouped.push(digit);
    }
    grouped
}

fn render(value: f64, min_decimals: usize, max_decimals: usize, locale: &str) -> String {
    let (decimal, separator) = symbols(locale);
    let fixed = format!("{:.*}", max_decimals, value.abs());
    let (whole, fraction) = fixed.split_once('.').unwrap_or((&fixed, ""));
    let mut fraction = fraction.to_owned();
    while fraction.len() > min_decimals && fraction.ends_with('0') {
        fraction.pop();
    }

    let negative = value < 0.0 && (whole != "0" || fraction.chars().any(|digit| digit != '0'));
    let mut text = String::new();
    if negative {
        text.push('-');
    }
    text.push_str(&group(whole, separator));
    if !fraction.is_empty() {
        text.push(decimal);
        text.push_str(&fraction);
    }
    text
}

/// $value with at most $max_decimals decimals (`Number::format(maxPrecision)`).
pub fn number(value: f64, max_decimals: usize, locale: &str) -> String {
    render(value, 0, max_decimals, locale)
}

/// $value with exactly $decimals decimals.
pub fn decimal(value: f64, decimals: usize, locale: &str) -> String {
    render(value, decimals, decimals, locale)
}

/// The symbol of the currency $code.
pub fn currency_symbol(code: &str) -> &str {
    match code {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "JPY" => "¥",
        "CHF" => "CHF",
        other => other,
    }
}

/// $value as an amount of $code (`€1,234.50`, `1.234,50 €`).
pub fn currency(value: f64, code: &str, locale: &str) -> String {
    let amount = decimal(value.abs(), 2, locale);
    let symbol = currency_symbol(code);
    let sign = if value < 0.0 && amount.chars().any(|digit| digit.is_ascii_digit() && digit != '0') { "-" } else { "" };

    if symbols(locale).0 == ',' { format!("{sign}{amount}\u{a0}{symbol}") } else { format!("{sign}{symbol}{amount}") }
}

/// The parts of a stored date or date-time (`2026-12-05`, `2026-12-05 14:30:00`,
/// `2026-12-05T14:30:00Z`).
fn parts(value: &Value) -> Option<(String, String, String, Option<(u32, String)>)> {
    let text = value.as_str()?.trim();
    if text.len() < 10 {
        return None;
    }
    let (year, month, day) = (text.get(0..4)?, text.get(5..7)?, text.get(8..10)?);
    if !year.chars().chain(month.chars()).chain(day.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }

    let time = text.get(11..16).and_then(|time| {
        let (hour, minute) = time.split_once(':')?;
        Some((hour.parse::<u32>().ok()?, minute.to_owned()))
    });

    Some((year.to_owned(), month.to_owned(), day.to_owned(), time))
}

/// A date the reader's way (`isoFormat('L')`).
pub fn date(value: &Value, locale: &str) -> String {
    let Some((year, month, day, _)) = parts(value) else {
        return String::new();
    };

    match locale.split(['-', '_']).next().unwrap_or("en") {
        "en" => format!("{month}/{day}/{year}"),
        _ => format!("{day}.{month}.{year}"),
    }
}

/// A time the reader's way (`isoFormat('LT')`).
pub fn time(value: &Value, locale: &str) -> String {
    let Some((hour, minute)) = parts(value).and_then(|(.., time)| time).or_else(|| {
        let text = value.as_str()?;
        let (hour, minute) = text.get(0..5)?.split_once(':')?;
        Some((hour.parse().ok()?, minute.to_owned()))
    }) else {
        return String::new();
    };

    match locale.split(['-', '_']).next().unwrap_or("en") {
        "en" => {
            let suffix = if hour < 12 { "AM" } else { "PM" };
            let hour = match hour % 12 {
                0 => 12,
                other => other,
            };
            format!("{hour}:{minute} {suffix}")
        }
        _ => format!("{hour:02}:{minute}"),
    }
}

/// A date with time (`isoFormat('L LT')`).
pub fn date_time(value: &Value, locale: &str) -> String {
    let date = date(value, locale);
    if date.is_empty() {
        return date;
    }

    let time = time(value, locale);
    if time.is_empty() { date } else { format!("{date} {time}") }
}

/// The number in $value, when it is one (`"12.5"` included).
pub fn numeric(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn numbers_follow_the_locale() {
        assert_eq!(number(1234.5, 2, "en"), "1,234.5");
        assert_eq!(number(1234.5, 2, "de"), "1.234,5");
        assert_eq!(number(3.0, 2, "en"), "3");
        assert_eq!(decimal(-0.004, 2, "en"), "0.00");
        assert_eq!(currency(1234.5, "EUR", "de"), "1.234,50\u{a0}€");
        assert_eq!(currency(1234.5, "EUR", "en"), "€1,234.50");
    }

    #[test]
    fn dates_follow_the_locale() {
        let value = json!("2026-12-05 14:30:00");
        assert_eq!(date_time(&value, "en"), "12/05/2026 2:30 PM");
        assert_eq!(date_time(&value, "de"), "05.12.2026 14:30");
        assert_eq!(date(&json!("2026-01-02"), "de"), "02.01.2026");
        assert_eq!(date(&json!(null), "de"), "");
    }
}
