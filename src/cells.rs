//! The display text of a list cell, the same for every rendering mode (PHP `ListCellFormatter`). A value is a
//! row value as read from the database: numbers, decimals as strings (`"12.50"`), dates as `2026-01-15` and
//! `2026-01-15 10:00:00`, booleans as `0`/`1` and JSON columns as objects.
//!
//! The number, date and currency notation is written here rather than taken from [`crate::format`], because PHP
//! formats with ICU and Carbon: per locale symbols and patterns, ICU's rounding and a date without time shown at
//! midnight. Only the locales noerd supports (`Locales::SUPPORTED`) are known; any other reads as `en-US`.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::i18n;

/// The colors a badge may name.
pub const BADGE_COLORS: [&str; 4] = ["green", "yellow", "red", "gray"];

/// Who reads the list, as PHP finds out per request.
#[derive(Clone, Debug)]
pub struct Formatting {
    /// The interface language, `app()->getLocale()` (`en`, `de`): the language of `__()`.
    pub language: String,
    /// The language of translatable values: `session('selectedLanguage') ?? app()->getLocale()`.
    pub content_language: String,
    /// The notation of numbers and dates, `FormatHelper::locale()` (`de-DE`): the user's `format_locale`, else
    /// the tenant's `NoerdSettings::locale`, else [`default_locale`] of the interface language.
    pub locale: String,
    /// The tenant currency, `CurrencyHelper::codeForTenant()`: `NoerdSettings::currency`, else
    /// `config('noerd.currency.default')`, else `EUR`.
    pub currency: String,
}

impl Formatting {
    /// The formatting of a reader without settings of their own: `language` everywhere, its default locale and
    /// euros.
    pub fn for_language(language: &str) -> Self {
        Self {
            language: language.to_owned(),
            content_language: language.to_owned(),
            locale: default_locale(language).to_owned(),
            currency: "EUR".to_owned(),
        }
    }
}

/// Resolves the id in a foreign-key column to the title of its record (PHP `RelationTitleResolverService`).
pub trait RelationTitles {
    fn title(&self, field: &str, id: &Value) -> Option<String>;
}

impl<F: Fn(&str, &Value) -> Option<String>> RelationTitles for F {
    fn title(&self, field: &str, id: &Value) -> Option<String> {
        self(field, id)
    }
}

/// The normalised shape of a `coloredText` value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColoredText {
    pub text: String,
    pub class: String,
    pub prefix: String,
    pub prefix_class: String,
    pub icon: Option<String>,
    pub icon_class: String,
    pub styled: bool,
}

/// The normalised shape of a `badgeWithText` value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BadgeWithText {
    pub badge: String,
    pub variant: String,
    pub text: String,
}

/// The picture of a `preview` cell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub url: Option<String>,
    pub icon: Option<String>,
    pub class: String,
    pub label: String,
}

/// A row value has no enums, so it is its own scalar (PHP unwraps a backed enum to its value).
pub fn scalar(value: &Value) -> &Value {
    value
}

/// The untranslated label of the option `value` picks; options are a list of `{value, label}` maps or a map of
/// value to label.
pub fn badge_label(value: &Value, options: &Value) -> String {
    let wanted = text(value);

    for (key, option) in entries(options) {
        let (option_value, label) = if is_array(option) {
            let option_value = field(option, "value").cloned();
            let label = field(option, "label").cloned().or_else(|| option_value.clone());
            (option_value, label)
        } else {
            (Some(key), Some(option.clone()))
        };

        if option_value.is_some_and(|option_value| php_string(&option_value) == wanted) {
            return text(label.as_ref().unwrap_or(value));
        }
    }

    wanted
}

/// The known color of the option a badge shows.
pub fn badge_color(value: &Value, options: &Value) -> Option<&'static str> {
    let wanted = text(value);

    entries(options)
        .into_iter()
        .find(|(_, option)| is_array(option) && field(option, "value").is_some_and(|value| php_string(value) == wanted))
        .and_then(|(_, option)| {
            field(option, "color")?
                .as_str()
                .and_then(|color| BADGE_COLORS.into_iter().find(|known| *known == color))
        })
}

/// The display text of `value` in a list column (`type`, `options`, `field`, `translatable` of the YAML column).
/// A column's `decimals` and `currency` are not read: numbers show at most two decimals and amounts are in the
/// tenant currency, as in PHP.
pub fn format(
    value: &Value,
    column: &Map<String, Value>,
    formatting: &Formatting,
    titles: &impl RelationTitles,
) -> String {
    let ty = column.get("type").and_then(Value::as_str).unwrap_or("text");

    if column.get("translatable") == Some(&Value::Bool(true)) && is_array(value) {
        let filled = filled_entries(value);
        let text = normalize_display_value(&filled, &formatting.content_language);
        return if ty == "richText" { plain(&text) } else { text };
    }

    let yes_no = |yes: bool, no: &str| {
        if yes {
            i18n::translate(&formatting.language, "Yes")
        } else {
            no.to_owned()
        }
    };

    match ty {
        "currency" => php_number(value).map_or_else(
            || text(value),
            |number| money(number, &formatting.currency, &formatting.locale),
        ),
        "date" => stamp(value)
            .map(|stamp| render(&stamp, notation(&formatting.locale).date))
            .unwrap_or_default(),
        "datetime" => stamp(value)
            .map(|stamp| date_time(&stamp, &formatting.locale))
            .unwrap_or_default(),
        "time" => stamp(value)
            .map(|stamp| render(&stamp, notation(&formatting.locale).time))
            .unwrap_or_default(),
        "number" => php_number(value).map_or_else(|| text(value), |number| self::number(number, 2, &formatting.locale)),
        "bool" => yes_no(truthy(value), &i18n::translate(&formatting.language, "No")),
        "boolCheck" => yes_no(truthy(value), ""),
        "badge" => i18n::translate(
            &formatting.language,
            &badge_label(value, column.get("options").unwrap_or(&Value::Null)),
        ),
        "relationBadge" => relation_title(&column.get("field").map(php_string).unwrap_or_default(), value, titles),
        "customAttribute" => normalize_display_value(value, &formatting.content_language),
        "badgeWithText" => {
            let BadgeWithText { badge, text, .. } = badge_with_text(value);
            line(&[&badge, &text])
        }
        "coloredText" => {
            let colored = colored_text(value);
            line(&[mb_trim(&colored.prefix), &colored.text])
        }
        "richText" => plain(&text(value)),
        "preview" => preview(value).and_then(|preview| preview.url).unwrap_or_default(),
        _ => text(value),
    }
}

/// The plain text of an untyped value; a list or map joins its scalar items with `, `.
pub fn text(value: &Value) -> String {
    match value {
        Value::Array(items) => join_scalars(items.iter()),
        Value::Object(items) => join_scalars(items.values()),
        scalar => php_string(scalar),
    }
}

/// The title of the record the foreign key `value` in `field` names, empty without one.
pub fn relation_title(field: &str, value: &Value, titles: &impl RelationTitles) -> String {
    if value.is_null() || value.as_str() == Some("") || is_array(value) || field.is_empty() {
        return String::new();
    }

    titles.title(field, value).unwrap_or_default()
}

/// A `coloredText` value: a plain value, or a map of `text`, `class`, `prefix`, `prefixClass`, `icon` and
/// `iconClass`.
pub fn colored_text(value: &Value) -> ColoredText {
    let styled = is_array(value);
    let get = |key: &str| if styled { field(value, key) } else { None };
    let text_value = if styled { field(value, "text") } else { Some(value) };

    ColoredText {
        text: text_value.map(text).unwrap_or_default(),
        class: get("class").map(php_string).unwrap_or_default(),
        prefix: get("prefix").map(text).unwrap_or_default(),
        prefix_class: get("prefixClass").map(php_string).unwrap_or_default(),
        icon: non_empty_string(get("icon")),
        icon_class: get("iconClass").map_or_else(|| "text-gray-500".to_owned(), php_string),
        styled,
    }
}

/// A `badgeWithText` value: a plain value is the text, a map has `badge`, `variant` and `text`.
pub fn badge_with_text(value: &Value) -> BadgeWithText {
    if !is_array(value) {
        return BadgeWithText {
            badge: String::new(),
            variant: "primary".to_owned(),
            text: text(value),
        };
    }

    BadgeWithText {
        badge: field(value, "badge").map(text).unwrap_or_default(),
        variant: field(value, "variant").map_or_else(|| "primary".to_owned(), php_string),
        text: field(value, "text").map(text).unwrap_or_default(),
    }
}

/// The picture of a `preview` cell: a URL, or a map of `url`, `icon`, `class` and `label`; `None` when there is
/// nothing to show.
pub fn preview(value: &Value) -> Option<Preview> {
    let (url, icon) = match value {
        Value::String(url) => (non_empty(url), None),
        Value::Array(_) | Value::Object(_) => (
            non_empty_string(field(value, "url")),
            non_empty_string(field(value, "icon")),
        ),
        _ => return None,
    };

    if url.is_none() && icon.is_none() {
        return None;
    }

    Some(Preview {
        url,
        icon,
        class: field(value, "class").map_or_else(|| "bg-gray-100 text-gray-500".to_owned(), php_string),
        label: field(value, "label").map(php_string).unwrap_or_default(),
    })
}

/// Whether a value reads as yes: a model without a boolean cast hands over `1` or `"0"` (PHP
/// `FILTER_VALIDATE_BOOLEAN`: `1`, `true`, `on`, `yes`).
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(yes) => *yes,
        Value::Number(_) | Value::String(_) => {
            let text = php_string(value);
            let text = text
                .trim_matches([' ', '\t', '\n', '\r', '\u{b}', '\0'])
                .to_ascii_lowercase();
            matches!(text.as_str(), "1" | "true" | "on" | "yes")
        }
        _ => false,
    }
}

/// The supported locale of a language (`de` is `de-DE`), `en-US` for an unknown one (PHP `Locales::defaultFor`).
pub fn default_locale(language: &str) -> &'static str {
    let normalized = normalize_locale(language);
    if let Some(locale) = NOTATIONS
        .iter()
        .map(|(locale, _)| *locale)
        .find(|locale| *locale == normalized)
    {
        return locale;
    }

    match normalized.split('-').next().unwrap_or_default() {
        "de" => "de-DE",
        "fr" => "fr-FR",
        "it" => "it-IT",
        "nl" => "nl-NL",
        "es" => "es-ES",
        "pt" => "pt-PT",
        "pl" => "pl-PL",
        "cs" => "cs-CZ",
        "da" => "da-DK",
        "sv" => "sv-SE",
        "nb" | "no" => "nb-NO",
        "fi" => "fi-FI",
        "ro" => "ro-RO",
        "bg" => "bg-BG",
        _ => "en-US",
    }
}

/// `value` with at most `max_decimals` decimals in the notation of `locale` (PHP `FormatHelper::number`).
pub fn number(value: f64, max_decimals: usize, locale: &str) -> String {
    let notation = notation(locale);
    let (whole, fraction) = round_half_even(value, max_decimals);
    let fraction = fraction.trim_end_matches('0');
    let mut digits = group(&whole, notation.group);
    if !fraction.is_empty() {
        digits = format!("{digits}{}{fraction}", notation.decimal);
    }

    if is_negative(value, &whole, fraction) {
        format!("{}{digits}", notation.minus)
    } else {
        digits
    }
}

/// `value` as an amount of the currency `code` in the notation of `locale` (PHP `Number::currency`).
pub fn money(value: f64, code: &str, locale: &str) -> String {
    let notation = notation(locale);
    let (whole, fraction) = round_half_even(value, 2);
    let amount = format!(
        "{}{}{fraction}",
        group(&whole, notation.money_group),
        notation.money_decimal
    );
    let symbol = symbol(notation, code);
    let minus = if is_negative(value, &whole, &fraction) {
        notation.minus
    } else {
        ""
    };

    match notation.money {
        Money::Suffix => format!("{minus}{amount}\u{a0}{symbol}"),
        Money::Prefix => {
            let space = if symbol.ends_with(char::is_alphabetic) {
                "\u{a0}"
            } else {
                ""
            };
            format!("{minus}{symbol}{space}{amount}")
        }
        Money::SpacedPrefix => format!("{minus}{symbol}\u{a0}{amount}"),
        Money::Swiss if minus.is_empty() => format!("{symbol}\u{a0}{amount}"),
        Money::Swiss => format!("{symbol}{minus}{amount}"),
        Money::Dutch => format!("{symbol}\u{a0}{minus}{amount}"),
    }
}

/// Where the symbol of an amount goes and how its sign is written.
#[derive(Clone, Copy)]
enum Money {
    /// `1.234,50 €`, `-1.234,50 €`.
    Suffix,
    /// `€1,234.50`, `CHF 1,234.50`: a space only after a symbol ending in a letter.
    Prefix,
    /// `€ 1.234,50`, `-€ 1.234,50`.
    SpacedPrefix,
    /// `EUR 1’234.50`, `EUR-1’234.50`.
    Swiss,
    /// `€ 1.234,50`, `€ -1.234,50`.
    Dutch,
}

/// The ICU and Carbon notation of a locale.
struct Notation {
    decimal: &'static str,
    group: &'static str,
    minus: &'static str,
    money_decimal: &'static str,
    money_group: &'static str,
    money: Money,
    /// The symbols of EUR, USD, GBP, CHF, CZK and DKK.
    symbols: [&'static str; 6],
    /// Carbon's `L` pattern.
    date: &'static str,
    /// Carbon's `LT` pattern.
    time: &'static str,
}

const CURRENCIES: [&str; 6] = ["EUR", "USD", "GBP", "CHF", "CZK", "DKK"];

const fn notation_of(
    decimal: &'static str,
    group: &'static str,
    money: Money,
    symbols: [&'static str; 6],
    date: &'static str,
    time: &'static str,
) -> Notation {
    Notation {
        decimal,
        group,
        minus: "-",
        money_decimal: decimal,
        money_group: group,
        money,
        symbols,
        date,
        time,
    }
}

const NBSP: &str = "\u{a0}";
const NNBSP: &str = "\u{202f}";
const APOSTROPHE: &str = "\u{2019}";
const PLAIN: [&str; 6] = ["€", "$", "£", "CHF", "CZK", "DKK"];
const BRITISH: [&str; 6] = ["€", "US$", "£", "CHF", "CZK", "DKK"];
const FRENCH: [&str; 6] = ["€", "$US", "£GB", "CHF", "CZK", "DKK"];
const ITALIAN: [&str; 6] = ["€", "USD", "£", "CHF", "CZK", "DKK"];

static NOTATIONS: [(&str, Notation); 22] = [
    (
        "de-DE",
        notation_of(",", ".", Money::Suffix, PLAIN, "DD.MM.YYYY", "HH:mm"),
    ),
    (
        "de-AT",
        Notation {
            money_group: ".",
            ..notation_of(",", NBSP, Money::SpacedPrefix, PLAIN, "DD.MM.YYYY", "HH:mm")
        },
    ),
    (
        "de-CH",
        notation_of(
            ".",
            APOSTROPHE,
            Money::Swiss,
            ["EUR", "$", "£", "CHF", "CZK", "DKK"],
            "DD.MM.YYYY",
            "HH:mm",
        ),
    ),
    (
        "en-US",
        notation_of(".", ",", Money::Prefix, PLAIN, "MM/DD/YYYY", "h:mm A"),
    ),
    (
        "en-GB",
        notation_of(".", ",", Money::Prefix, BRITISH, "DD/MM/YYYY", "HH:mm"),
    ),
    (
        "en-IE",
        notation_of(".", ",", Money::Prefix, BRITISH, "DD-MM-YYYY", "HH:mm"),
    ),
    (
        "fr-FR",
        notation_of(",", NNBSP, Money::Suffix, FRENCH, "DD/MM/YYYY", "HH:mm"),
    ),
    (
        "fr-CH",
        Notation {
            money_decimal: ".",
            ..notation_of(",", NNBSP, Money::Suffix, FRENCH, "DD.MM.YYYY", "HH:mm")
        },
    ),
    (
        "it-IT",
        notation_of(",", ".", Money::Suffix, ITALIAN, "DD/MM/YYYY", "HH:mm"),
    ),
    (
        "it-CH",
        notation_of(".", APOSTROPHE, Money::Swiss, ITALIAN, "DD.MM.YYYY", "HH:mm"),
    ),
    (
        "nl-NL",
        notation_of(",", ".", Money::Dutch, BRITISH, "DD-MM-YYYY", "HH:mm"),
    ),
    (
        "nl-BE",
        notation_of(",", ".", Money::Dutch, BRITISH, "DD/MM/YYYY", "HH:mm"),
    ),
    (
        "es-ES",
        notation_of(
            ",",
            ".",
            Money::Suffix,
            ["€", "US$", "GBP", "CHF", "CZK", "DKK"],
            "DD/MM/YYYY",
            "H:mm",
        ),
    ),
    (
        "pt-PT",
        notation_of(",", NBSP, Money::Suffix, BRITISH, "DD/MM/YYYY", "HH:mm"),
    ),
    (
        "pl-PL",
        notation_of(
            ",",
            NBSP,
            Money::Suffix,
            ["€", "USD", "GBP", "CHF", "CZK", "DKK"],
            "DD.MM.YYYY",
            "HH:mm",
        ),
    ),
    (
        "cs-CZ",
        notation_of(
            ",",
            NBSP,
            Money::Suffix,
            ["€", "US$", "£", "CHF", "Kč", "DKK"],
            "DD. MM. YYYY",
            "HH:mm",
        ),
    ),
    (
        "da-DK",
        notation_of(
            ",",
            ".",
            Money::Suffix,
            ["€", "US$", "£", "CHF", "CZK", "kr."],
            "DD.MM.YYYY",
            "HH:mm",
        ),
    ),
    (
        "sv-SE",
        Notation {
            minus: "\u{2212}",
            ..notation_of(
                ",",
                NBSP,
                Money::Suffix,
                ["€", "US$", "GBP", "CHF", "CZK", "Dkr"],
                "YYYY-MM-DD",
                "HH:mm",
            )
        },
    ),
    (
        "nb-NO",
        Notation {
            minus: "\u{2212}",
            ..notation_of(",", NBSP, Money::Suffix, ITALIAN, "DD.MM.YYYY", "HH:mm")
        },
    ),
    (
        "fi-FI",
        Notation {
            minus: "\u{2212}",
            ..notation_of(",", NBSP, Money::Suffix, PLAIN, "D.M.YYYY", "HH.mm")
        },
    ),
    (
        "ro-RO",
        notation_of(
            ",",
            ".",
            Money::Suffix,
            ["EUR", "USD", "GBP", "CHF", "CZK", "DKK"],
            "DD.MM.YYYY",
            "H:mm",
        ),
    ),
    (
        "bg-BG",
        notation_of(
            ",",
            NBSP,
            Money::Suffix,
            ["€", "щ.д.", "GBP", "CHF", "CZK", "DKK"],
            "D.MM.YYYY",
            "H:mm",
        ),
    ),
];

fn notation(locale: &str) -> &'static Notation {
    let locale = normalize_locale(locale);
    let found = NOTATIONS
        .iter()
        .find(|(known, _)| *known == locale)
        .or_else(|| NOTATIONS.iter().find(|(known, _)| *known == "en-US"));
    &found.expect("en-US is known").1
}

/// `de_de` and `de-de` are `de-DE` (PHP `Locales::normalize`).
fn normalize_locale(locale: &str) -> String {
    let locale = mb_trim(locale);
    match locale.split_once(['-', '_']) {
        Some((language, region)) if !region.is_empty() => {
            format!("{}-{}", language.to_lowercase(), region.to_uppercase())
        }
        Some((language, _)) => language.to_lowercase(),
        None => locale.to_lowercase(),
    }
}

fn symbol(notation: &Notation, code: &str) -> String {
    CURRENCIES
        .iter()
        .position(|known| *known == code)
        .map_or_else(|| code.to_owned(), |index| notation.symbols[index].to_owned())
}

/// The whole and fraction digits of `|value|` rounded to `decimals`, half to even on its shortest decimal form,
/// as ICU rounds (`2.675` is `2.68`, `1.005` is `1.00`).
fn round_half_even(value: f64, decimals: usize) -> (String, String) {
    let shortest = format!("{}", value.abs());
    let (whole, fraction) = shortest.split_once('.').unwrap_or((&shortest, ""));
    let mut digits: Vec<u8> = whole
        .bytes()
        .chain(fraction.bytes().chain(std::iter::repeat(b'0')).take(decimals))
        .map(|digit| digit - b'0')
        .collect();
    let dropped = fraction.as_bytes().get(decimals..).unwrap_or_default();

    let round_up = match dropped.first() {
        Some(b'6'..=b'9') => true,
        Some(b'5') => {
            dropped[1..].iter().any(|digit| *digit != b'0') || digits.last().is_some_and(|last| last % 2 == 1)
        }
        _ => false,
    };
    if round_up {
        increment(&mut digits);
    }

    let split = digits.len() - decimals;
    let text = |digits: &[u8]| digits.iter().map(|digit| char::from(b'0' + digit)).collect::<String>();
    (text(&digits[..split]), text(&digits[split..]))
}

fn increment(digits: &mut Vec<u8>) {
    for digit in digits.iter_mut().rev() {
        if *digit == 9 {
            *digit = 0;
        } else {
            *digit += 1;
            return;
        }
    }
    digits.insert(0, 1);
}

/// A negative value that does not round to zero.
fn is_negative(value: f64, whole: &str, fraction: &str) -> bool {
    value < 0.0 && whole.chars().chain(fraction.chars()).any(|digit| digit != '0')
}

fn group(digits: &str, separator: &str) -> String {
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push_str(separator);
        }
        grouped.push(digit);
    }
    grouped
}

/// A moment read from a stored value, as `Carbon::parse` reads the date and time columns.
struct Stamp {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
}

/// `2026-01-15`, `2026-01-15 10:00:00`, `2026-01-15T10:00:00.000000Z`; empty values (`null`, `''`, `"0"`, `0`)
/// and other text read as nothing. The time zone is kept, not converted, as Carbon keeps it.
fn stamp(value: &Value) -> Option<Stamp> {
    let text = value.as_str()?.trim();
    let date = text.get(..10)?;
    let [year, month, day]: [&str; 3] = date.split('-').collect::<Vec<_>>().try_into().ok()?;
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }

    let (hour, minute) = match text.get(10..) {
        Some("") => (0, 0),
        Some(time) if time.starts_with([' ', 'T']) => {
            let (hour, minute) = time[1..]
                .split(':')
                .take(2)
                .collect::<Vec<_>>()
                .try_into()
                .ok()
                .map(|[h, m]: [&str; 2]| (h, m))?;
            (
                hour.parse().ok().filter(|hour| *hour < 24)?,
                minute.get(..2)?.parse().ok().filter(|minute| *minute < 60)?,
            )
        }
        _ => return None,
    };

    Some(Stamp {
        year: year.parse().ok()?,
        month: month.parse().ok()?,
        day: day.parse().ok()?,
        hour,
        minute,
    })
}

fn date_time(stamp: &Stamp, locale: &str) -> String {
    let notation = notation(locale);
    format!("{} {}", render(stamp, notation.date), render(stamp, notation.time))
}

/// `stamp` in a Carbon `isoFormat` pattern of the tokens `YYYY`, `MM`, `M`, `DD`, `D`, `HH`, `H`, `h`, `mm`, `A`.
fn render(stamp: &Stamp, pattern: &str) -> String {
    const TOKENS: [&str; 10] = ["YYYY", "MM", "M", "DD", "D", "HH", "H", "h", "mm", "A"];
    let twelve = match stamp.hour % 12 {
        0 => 12,
        hour => hour,
    };

    let mut text = String::new();
    let mut rest = pattern;
    while !rest.is_empty() {
        let Some(token) = TOKENS.iter().find(|token| rest.starts_with(**token)) else {
            let literal = rest.chars().next().expect("not empty");
            text.push(literal);
            rest = &rest[literal.len_utf8()..];
            continue;
        };

        text.push_str(&match *token {
            "YYYY" => format!("{:04}", stamp.year),
            "MM" => format!("{:02}", stamp.month),
            "M" => stamp.month.to_string(),
            "DD" => format!("{:02}", stamp.day),
            "D" => stamp.day.to_string(),
            "HH" => format!("{:02}", stamp.hour),
            "H" => stamp.hour.to_string(),
            "h" => twelve.to_string(),
            "mm" => format!("{:02}", stamp.minute),
            _ => (if stamp.hour < 12 { "AM" } else { "PM" }).to_owned(),
        });
        rest = &rest[token.len()..];
    }
    text
}

/// The text of a translatable or custom attribute value: the content language's entry, else the first filled
/// one; JSON text is decoded first (PHP `RelationFieldDefinition::normalizeDisplayValue`).
fn normalize_display_value(value: &Value, language: &str) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(decoded @ (Value::Array(_) | Value::Object(_))) => normalize_display_value(&decoded, language),
            _ => text.clone(),
        },
        Value::Object(entries) => entries
            .get(language)
            .filter(|entry| is_scalar(entry))
            .map(php_string)
            .unwrap_or_else(|| first_filled(entries.values())),
        Value::Array(items) => first_filled(items.iter()),
        scalar => php_string(scalar),
    }
}

fn first_filled<'a>(mut items: impl Iterator<Item = &'a Value>) -> String {
    items
        .find(|item| is_scalar(item) && item.as_str() != Some(""))
        .map(php_string)
        .unwrap_or_default()
}

/// `value` without its `null` and `''` entries (PHP `array_filter`).
fn filled_entries(value: &Value) -> Value {
    let filled = |item: &Value| !item.is_null() && item.as_str() != Some("");
    match value {
        Value::Object(entries) => Value::Object(
            entries
                .iter()
                .filter(|(_, item)| filled(item))
                .map(|(key, item)| (key.clone(), item.clone()))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().filter(|item| filled(item)).cloned().collect()),
        other => other.clone(),
    }
}

/// The start of a rich text without its markup: at most 120 columns wide, cut with `…`.
fn plain(html: &str) -> String {
    strimwidth(mb_trim(&html_entity_decode(&strip_tags(html))), 120, '…')
}

/// The parts that are not empty, joined with a space.
fn line(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The entries of a PHP array: list indexes or map keys with their items.
fn entries(options: &Value) -> Vec<(Value, &Value)> {
    match options {
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, item)| (Value::from(index), item))
            .collect(),
        Value::Object(items) => items
            .iter()
            .map(|(key, item)| (Value::from(key.as_str()), item))
            .collect(),
        _ => Vec::new(),
    }
}

/// `$value[$key] ?? null` of a PHP array: a list has no string keys.
fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object()?.get(key).filter(|item| !item.is_null())
}

fn is_array(value: &Value) -> bool {
    matches!(value, Value::Array(_) | Value::Object(_))
}

fn is_scalar(value: &Value) -> bool {
    matches!(value, Value::Bool(_) | Value::Number(_) | Value::String(_))
}

fn non_empty(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

fn non_empty_string(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).and_then(non_empty)
}

fn join_scalars<'a>(items: impl Iterator<Item = &'a Value>) -> String {
    let filled = items.filter(|item| is_scalar(item) && item.as_str() != Some("") && item.as_bool() != Some(false));
    filled.map(php_string).collect::<Vec<_>>().join(", ")
}

/// PHP's `(string)` of a value: `true` is `1`, `false` and `null` are empty, a float has 14 significant digits.
fn php_string(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "1".to_owned(),
        Value::Number(number) if number.is_f64() => php_float(number.as_f64().unwrap_or_default()),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Array(_) | Value::Object(_) => "Array".to_owned(),
    }
}

/// A float as PHP writes it with `precision=14`: `0.1`, `12`, `1.0E+25`, `1.0E-5`.
fn php_float(value: f64) -> String {
    if value.is_nan() {
        return "NAN".to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-INF" } else { "INF" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }

    let scientific = format!("{:.13e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').expect("scientific notation");
    let digits: String = mantissa.replace('.', "").trim_end_matches('0').to_owned();
    let exponent: i32 = exponent.parse().expect("exponent");
    let sign = if value < 0.0 { "-" } else { "" };

    if !(-4..14).contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        return format!("{sign}{first}.{rest}E{exponent_sign}{}", exponent.abs());
    }

    let point = exponent + 1;
    let text = if point <= 0 {
        format!("0.{}{digits}", "0".repeat(point.unsigned_abs() as usize))
    } else if point as usize >= digits.len() {
        format!("{digits}{}", "0".repeat(point as usize - digits.len()))
    } else {
        format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
    };
    format!("{sign}{text}")
}

/// The number in `value` when PHP's `is_numeric` accepts it.
fn php_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => numeric_text(text),
        _ => None,
    }
}

fn numeric_text(text: &str) -> Option<f64> {
    let space = [' ', '\t', '\n', '\r', '\u{b}', '\u{c}'];
    let trimmed = text.trim_start_matches(space).trim_end_matches(space);
    let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    let (mantissa, exponent) = unsigned
        .split_once(['e', 'E'])
        .map_or((unsigned, None), |(m, e)| (m, Some(e)));

    let digits = mantissa.replacen('.', "", 1);
    let mantissa_ok = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit());
    let exponent_ok = exponent.is_none_or(|e| {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && e.chars().all(|c| c.is_ascii_digit())
    });

    if mantissa_ok && exponent_ok {
        trimmed.parse().ok()
    } else {
        None
    }
}

/// PHP's `mb_trim`: Unicode white space and NUL at both ends.
fn mb_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || c == '\0' || c == '\u{180e}')
}

/// PHP's `strip_tags`: drops tags and comments; a `<` before white space is text.
fn strip_tags(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;

    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let tag = &rest[start..];

        if tag[1..].starts_with(char::is_whitespace) {
            text.push('<');
            rest = &tag[1..];
        } else if let Some(comment) = tag.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
        } else {
            rest = tag_end(tag).map_or("", |end| &tag[end..]);
        }
    }

    text.push_str(rest);
    text
}

/// The byte after the `>` that closes the tag at the start of `tag`, minding quotes and nested `<`.
fn tag_end(tag: &str) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;

    for (index, character) in tag.char_indices() {
        match (quote, character) {
            (Some(open), _) if character == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '<') => depth += 1,
            (None, '>') => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }

    None
}

/// PHP's `html_entity_decode` (`ENT_QUOTES | ENT_HTML401`): the HTML 4.01 names and numeric references.
fn html_entity_decode(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];

        match rest[1..]
            .find(';')
            .and_then(|end| entity(&rest[1..=end]).map(|character| (character, end + 2)))
        {
            Some((character, length)) => {
                decoded.push(character);
                rest = &rest[length..];
            }
            None => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }

    decoded.push_str(rest);
    decoded
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code).filter(|character| allowed_in_html401(*character));
    }

    ENTITIES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, character)| *character)
}

fn allowed_in_html401(character: char) -> bool {
    let code = u32::from(character);
    matches!(code, 0x09 | 0x0a | 0x0d | 0x20..=0x7e | 0xa0..=0xd7ff)
        || (code >= 0xe000 && !(0xfdd0..=0xfdef).contains(&code) && code & 0xfffe != 0xfffe)
}

/// PHP's `mb_strimwidth($text, 0, $width, $marker)`: East Asian wide characters take two columns.
fn strimwidth(text: &str, width: usize, marker: char) -> String {
    if text.chars().map(column_width).sum::<usize>() <= width {
        return text.to_owned();
    }

    let mut cut = String::new();
    let mut used = column_width(marker);
    for character in text.chars() {
        used += column_width(character);
        if used > width {
            break;
        }
        cut.push(character);
    }
    cut.push(marker);
    cut
}

fn column_width(character: char) -> usize {
    let wide = matches!(
        u32::from(character),
        0x1100..=0x115f
            | 0x2329..=0x232a
            | 0x2e80..=0x303e
            | 0x3041..=0x33ff
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xa000..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe10..=0xfe19
            | 0xfe30..=0xfe6f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x1f300..=0x1f64f
            | 0x1f900..=0x1f9ff
            | 0x20000..=0x2fffd
            | 0x30000..=0x3fffd
    );
    if wide { 2 } else { 1 }
}

/// The HTML 4.01 named character references.
const ENTITIES: [(&str, char); 252] = [
    ("quot", '\u{22}'),
    ("amp", '\u{26}'),
    ("lt", '\u{3c}'),
    ("gt", '\u{3e}'),
    ("nbsp", '\u{a0}'),
    ("iexcl", '\u{a1}'),
    ("cent", '\u{a2}'),
    ("pound", '\u{a3}'),
    ("curren", '\u{a4}'),
    ("yen", '\u{a5}'),
    ("brvbar", '\u{a6}'),
    ("sect", '\u{a7}'),
    ("uml", '\u{a8}'),
    ("copy", '\u{a9}'),
    ("ordf", '\u{aa}'),
    ("laquo", '\u{ab}'),
    ("not", '\u{ac}'),
    ("shy", '\u{ad}'),
    ("reg", '\u{ae}'),
    ("macr", '\u{af}'),
    ("deg", '\u{b0}'),
    ("plusmn", '\u{b1}'),
    ("sup2", '\u{b2}'),
    ("sup3", '\u{b3}'),
    ("acute", '\u{b4}'),
    ("micro", '\u{b5}'),
    ("para", '\u{b6}'),
    ("middot", '\u{b7}'),
    ("cedil", '\u{b8}'),
    ("sup1", '\u{b9}'),
    ("ordm", '\u{ba}'),
    ("raquo", '\u{bb}'),
    ("frac14", '\u{bc}'),
    ("frac12", '\u{bd}'),
    ("frac34", '\u{be}'),
    ("iquest", '\u{bf}'),
    ("Agrave", '\u{c0}'),
    ("Aacute", '\u{c1}'),
    ("Acirc", '\u{c2}'),
    ("Atilde", '\u{c3}'),
    ("Auml", '\u{c4}'),
    ("Aring", '\u{c5}'),
    ("AElig", '\u{c6}'),
    ("Ccedil", '\u{c7}'),
    ("Egrave", '\u{c8}'),
    ("Eacute", '\u{c9}'),
    ("Ecirc", '\u{ca}'),
    ("Euml", '\u{cb}'),
    ("Igrave", '\u{cc}'),
    ("Iacute", '\u{cd}'),
    ("Icirc", '\u{ce}'),
    ("Iuml", '\u{cf}'),
    ("ETH", '\u{d0}'),
    ("Ntilde", '\u{d1}'),
    ("Ograve", '\u{d2}'),
    ("Oacute", '\u{d3}'),
    ("Ocirc", '\u{d4}'),
    ("Otilde", '\u{d5}'),
    ("Ouml", '\u{d6}'),
    ("times", '\u{d7}'),
    ("Oslash", '\u{d8}'),
    ("Ugrave", '\u{d9}'),
    ("Uacute", '\u{da}'),
    ("Ucirc", '\u{db}'),
    ("Uuml", '\u{dc}'),
    ("Yacute", '\u{dd}'),
    ("THORN", '\u{de}'),
    ("szlig", '\u{df}'),
    ("agrave", '\u{e0}'),
    ("aacute", '\u{e1}'),
    ("acirc", '\u{e2}'),
    ("atilde", '\u{e3}'),
    ("auml", '\u{e4}'),
    ("aring", '\u{e5}'),
    ("aelig", '\u{e6}'),
    ("ccedil", '\u{e7}'),
    ("egrave", '\u{e8}'),
    ("eacute", '\u{e9}'),
    ("ecirc", '\u{ea}'),
    ("euml", '\u{eb}'),
    ("igrave", '\u{ec}'),
    ("iacute", '\u{ed}'),
    ("icirc", '\u{ee}'),
    ("iuml", '\u{ef}'),
    ("eth", '\u{f0}'),
    ("ntilde", '\u{f1}'),
    ("ograve", '\u{f2}'),
    ("oacute", '\u{f3}'),
    ("ocirc", '\u{f4}'),
    ("otilde", '\u{f5}'),
    ("ouml", '\u{f6}'),
    ("divide", '\u{f7}'),
    ("oslash", '\u{f8}'),
    ("ugrave", '\u{f9}'),
    ("uacute", '\u{fa}'),
    ("ucirc", '\u{fb}'),
    ("uuml", '\u{fc}'),
    ("yacute", '\u{fd}'),
    ("thorn", '\u{fe}'),
    ("yuml", '\u{ff}'),
    ("OElig", '\u{152}'),
    ("oelig", '\u{153}'),
    ("Scaron", '\u{160}'),
    ("scaron", '\u{161}'),
    ("Yuml", '\u{178}'),
    ("fnof", '\u{192}'),
    ("circ", '\u{2c6}'),
    ("tilde", '\u{2dc}'),
    ("Alpha", '\u{391}'),
    ("Beta", '\u{392}'),
    ("Gamma", '\u{393}'),
    ("Delta", '\u{394}'),
    ("Epsilon", '\u{395}'),
    ("Zeta", '\u{396}'),
    ("Eta", '\u{397}'),
    ("Theta", '\u{398}'),
    ("Iota", '\u{399}'),
    ("Kappa", '\u{39a}'),
    ("Lambda", '\u{39b}'),
    ("Mu", '\u{39c}'),
    ("Nu", '\u{39d}'),
    ("Xi", '\u{39e}'),
    ("Omicron", '\u{39f}'),
    ("Pi", '\u{3a0}'),
    ("Rho", '\u{3a1}'),
    ("Sigma", '\u{3a3}'),
    ("Tau", '\u{3a4}'),
    ("Upsilon", '\u{3a5}'),
    ("Phi", '\u{3a6}'),
    ("Chi", '\u{3a7}'),
    ("Psi", '\u{3a8}'),
    ("Omega", '\u{3a9}'),
    ("alpha", '\u{3b1}'),
    ("beta", '\u{3b2}'),
    ("gamma", '\u{3b3}'),
    ("delta", '\u{3b4}'),
    ("epsilon", '\u{3b5}'),
    ("zeta", '\u{3b6}'),
    ("eta", '\u{3b7}'),
    ("theta", '\u{3b8}'),
    ("iota", '\u{3b9}'),
    ("kappa", '\u{3ba}'),
    ("lambda", '\u{3bb}'),
    ("mu", '\u{3bc}'),
    ("nu", '\u{3bd}'),
    ("xi", '\u{3be}'),
    ("omicron", '\u{3bf}'),
    ("pi", '\u{3c0}'),
    ("rho", '\u{3c1}'),
    ("sigmaf", '\u{3c2}'),
    ("sigma", '\u{3c3}'),
    ("tau", '\u{3c4}'),
    ("upsilon", '\u{3c5}'),
    ("phi", '\u{3c6}'),
    ("chi", '\u{3c7}'),
    ("psi", '\u{3c8}'),
    ("omega", '\u{3c9}'),
    ("thetasym", '\u{3d1}'),
    ("upsih", '\u{3d2}'),
    ("piv", '\u{3d6}'),
    ("ensp", '\u{2002}'),
    ("emsp", '\u{2003}'),
    ("thinsp", '\u{2009}'),
    ("zwnj", '\u{200c}'),
    ("zwj", '\u{200d}'),
    ("lrm", '\u{200e}'),
    ("rlm", '\u{200f}'),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("sbquo", '\u{201a}'),
    ("ldquo", '\u{201c}'),
    ("rdquo", '\u{201d}'),
    ("bdquo", '\u{201e}'),
    ("dagger", '\u{2020}'),
    ("Dagger", '\u{2021}'),
    ("bull", '\u{2022}'),
    ("hellip", '\u{2026}'),
    ("permil", '\u{2030}'),
    ("prime", '\u{2032}'),
    ("Prime", '\u{2033}'),
    ("lsaquo", '\u{2039}'),
    ("rsaquo", '\u{203a}'),
    ("oline", '\u{203e}'),
    ("frasl", '\u{2044}'),
    ("euro", '\u{20ac}'),
    ("image", '\u{2111}'),
    ("weierp", '\u{2118}'),
    ("real", '\u{211c}'),
    ("trade", '\u{2122}'),
    ("alefsym", '\u{2135}'),
    ("larr", '\u{2190}'),
    ("uarr", '\u{2191}'),
    ("rarr", '\u{2192}'),
    ("darr", '\u{2193}'),
    ("harr", '\u{2194}'),
    ("crarr", '\u{21b5}'),
    ("lArr", '\u{21d0}'),
    ("uArr", '\u{21d1}'),
    ("rArr", '\u{21d2}'),
    ("dArr", '\u{21d3}'),
    ("hArr", '\u{21d4}'),
    ("forall", '\u{2200}'),
    ("part", '\u{2202}'),
    ("exist", '\u{2203}'),
    ("empty", '\u{2205}'),
    ("nabla", '\u{2207}'),
    ("isin", '\u{2208}'),
    ("notin", '\u{2209}'),
    ("ni", '\u{220b}'),
    ("prod", '\u{220f}'),
    ("sum", '\u{2211}'),
    ("minus", '\u{2212}'),
    ("lowast", '\u{2217}'),
    ("radic", '\u{221a}'),
    ("prop", '\u{221d}'),
    ("infin", '\u{221e}'),
    ("ang", '\u{2220}'),
    ("and", '\u{2227}'),
    ("or", '\u{2228}'),
    ("cap", '\u{2229}'),
    ("cup", '\u{222a}'),
    ("int", '\u{222b}'),
    ("there4", '\u{2234}'),
    ("sim", '\u{223c}'),
    ("cong", '\u{2245}'),
    ("asymp", '\u{2248}'),
    ("ne", '\u{2260}'),
    ("equiv", '\u{2261}'),
    ("le", '\u{2264}'),
    ("ge", '\u{2265}'),
    ("sub", '\u{2282}'),
    ("sup", '\u{2283}'),
    ("nsub", '\u{2284}'),
    ("sube", '\u{2286}'),
    ("supe", '\u{2287}'),
    ("oplus", '\u{2295}'),
    ("otimes", '\u{2297}'),
    ("perp", '\u{22a5}'),
    ("sdot", '\u{22c5}'),
    ("lceil", '\u{2308}'),
    ("rceil", '\u{2309}'),
    ("lfloor", '\u{230a}'),
    ("rfloor", '\u{230b}'),
    ("lang", '\u{2329}'),
    ("rang", '\u{232a}'),
    ("loz", '\u{25ca}'),
    ("spades", '\u{2660}'),
    ("clubs", '\u{2663}'),
    ("hearts", '\u{2665}'),
    ("diams", '\u{2666}'),
];

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// `ListCellFormatter::format()` in PHP: language, value, column, output.
    const FORMAT_CASES: &[(&str, &str, &str, &str)] = &[
        ("en", r#""Acme GmbH""#, r#"{"type":"text"}"#, "Acme GmbH"),
        ("en", r#"null"#, r#"{"type":"text"}"#, ""),
        ("en", r#"42"#, r#"{}"#, "42"),
        ("en", r#"12.5"#, r#"{}"#, "12.5"),
        ("en", r#"true"#, r#"{}"#, "1"),
        ("en", r#"false"#, r#"{}"#, ""),
        ("en", r#"["a", "", null, 3, false, true, [1]]"#, r#"{}"#, "a, 3, 1"),
        ("en", r#"{"x": "a", "y": "b"}"#, r#"{"type":"text"}"#, "a, b"),
        ("en", r#""1234.5""#, r#"{"type":"number"}"#, "1,234.5"),
        ("de", r#""1234.5""#, r#"{"type":"number"}"#, "1.234,5"),
        ("en", r#""12.50""#, r#"{"type":"number","decimals":3}"#, "12.5"),
        ("de", r#"1234567"#, r#"{"type":"number"}"#, "1.234.567"),
        ("en", r#""2.675""#, r#"{"type":"number"}"#, "2.68"),
        ("en", r#""abc""#, r#"{"type":"number"}"#, "abc"),
        ("en", r#"null"#, r#"{"type":"number"}"#, ""),
        ("en", r#""-0.001""#, r#"{"type":"number"}"#, "0"),
        ("en", r#""1234.5""#, r#"{"type":"currency"}"#, "\u{20ac}1,234.50"),
        ("de", r#""1234.5""#, r#"{"type":"currency"}"#, "1.234,50\u{a0}\u{20ac}"),
        (
            "de",
            r#""-12.5""#,
            r#"{"type":"currency","currency":"USD"}"#,
            "-12,50\u{a0}\u{20ac}",
        ),
        ("en", r#""n/a""#, r#"{"type":"currency"}"#, "n/a"),
        ("en", r#"null"#, r#"{"type":"currency"}"#, ""),
        ("en", r#""2026-01-15""#, r#"{"type":"date"}"#, "01/15/2026"),
        ("de", r#""2026-01-15""#, r#"{"type":"date"}"#, "15.01.2026"),
        (
            "en",
            r#""2026-01-15 14:05:00""#,
            r#"{"type":"datetime"}"#,
            "01/15/2026 2:05 PM",
        ),
        (
            "de",
            r#""2026-01-15 14:05:00""#,
            r#"{"type":"datetime"}"#,
            "15.01.2026 14:05",
        ),
        ("en", r#""2026-01-15""#, r#"{"type":"datetime"}"#, "01/15/2026 12:00 AM"),
        ("en", r#""2026-01-15 00:30:00""#, r#"{"type":"time"}"#, "12:30 AM"),
        ("de", r#""2026-01-15 00:30:00""#, r#"{"type":"time"}"#, "00:30"),
        ("en", r#"null"#, r#"{"type":"date"}"#, ""),
        ("en", r#""""#, r#"{"type":"datetime"}"#, ""),
        ("en", r#""0""#, r#"{"type":"date"}"#, ""),
        ("en", r#"1"#, r#"{"type":"bool"}"#, "Yes"),
        ("de", r#"1"#, r#"{"type":"bool"}"#, "Ja"),
        ("de", r#"0"#, r#"{"type":"bool"}"#, "Nein"),
        ("de", r#""yes""#, r#"{"type":"bool"}"#, "Ja"),
        ("de", r#"null"#, r#"{"type":"bool"}"#, "Nein"),
        ("de", r#"true"#, r#"{"type":"boolCheck"}"#, "Ja"),
        ("de", r#"false"#, r#"{"type":"boolCheck"}"#, ""),
        (
            "de",
            r#""active""#,
            r#"{"type":"badge","options":[{"value":"active","label":"Active","color":"green"},{"value":"inactive","label":"Inactive"}]}"#,
            "Aktiv",
        ),
        (
            "en",
            r#""active""#,
            r#"{"type":"badge","options":[{"value":"active","label":"Active","color":"green"}]}"#,
            "Active",
        ),
        (
            "de",
            r#"2"#,
            r#"{"type":"badge","options":{"1":"Open","2":"Done"}}"#,
            "Erledigt",
        ),
        ("de", r#"1"#, r#"{"type":"badge","options":["No","Yes"]}"#, "Ja"),
        (
            "de",
            r#""unknown""#,
            r#"{"type":"badge","options":[{"value":"active","label":"Active"}]}"#,
            "unknown",
        ),
        ("de", r#""x""#, r#"{"type":"badge","options":[{"value":"x"}]}"#, "x"),
        ("de", r#"null"#, r#"{"type":"badge"}"#, ""),
        ("en", r#"null"#, r#"{"type":"relationBadge","field":"user_id"}"#, ""),
        ("en", r#""""#, r#"{"type":"relationBadge","field":"user_id"}"#, ""),
        ("en", r#"[1]"#, r#"{"type":"relationBadge","field":"user_id"}"#, ""),
        ("en", r#"5"#, r#"{"type":"relationBadge"}"#, ""),
        (
            "en",
            r#"{"badge":"New","variant":"success","text":"Order 12"}"#,
            r#"{"type":"badgeWithText"}"#,
            "New Order 12",
        ),
        (
            "en",
            r#"{"badge":"","text":"Order 12"}"#,
            r#"{"type":"badgeWithText"}"#,
            "Order 12",
        ),
        ("en", r#""plain""#, r#"{"type":"badgeWithText"}"#, "plain"),
        (
            "en",
            r#"{"text":"Overdue","prefix":" ! ","class":"text-red-600"}"#,
            r#"{"type":"coloredText"}"#,
            "! Overdue",
        ),
        ("en", r#""Simple""#, r#"{"type":"coloredText"}"#, "Simple"),
        ("en", r#"{"prefix":"\u00a0x\u00a0"}"#, r#"{"type":"coloredText"}"#, "x"),
        (
            "en",
            r#""<p>Hello&nbsp;<b>World</b> &amp; &lt;you&gt; &#39;x&#39; &euro;</p>""#,
            r#"{"type":"richText"}"#,
            "Hello\u{a0}World & <you> 'x' \u{20ac}",
        ),
        (
            "en",
            r#""a < b and <span class=\"x>y\">c</span><!-- hidden --> d""#,
            r#"{"type":"richText"}"#,
            "a < b and c d",
        ),
        (
            "en",
            r#""<p>Lorem ipsum dolor sit amet, consetetur sadipscing elitr, sed diam nonumy eirmod tempor invidunt ut labore et dolore magna aliquyam erat, sed diam voluptua.</p>""#,
            r#"{"type":"richText"}"#,
            "Lorem ipsum dolor sit amet, consetetur sadipscing elitr, sed diam nonumy eirmod tempor invidunt ut labore et dolore mag\u{2026}",
        ),
        (
            "en",
            r#""\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e\u65e5\u672c\u8a9e""#,
            r#"{"type":"richText"}"#,
            "\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{2026}",
        ),
        ("en", r#""/storage/a.png""#, r#"{"type":"preview"}"#, "/storage/a.png"),
        ("en", r#"{"icon":"file"}"#, r#"{"type":"preview"}"#, ""),
        ("en", r#"{"url":"","icon":""}"#, r#"{"type":"preview"}"#, ""),
        ("en", r#"7"#, r#"{"type":"preview"}"#, ""),
        (
            "de",
            r#"{"en":"Shirt","de":"Hemd"}"#,
            r#"{"type":"text","translatable":true}"#,
            "Hemd",
        ),
        (
            "en",
            r#"{"de":"Hemd","en":""}"#,
            r#"{"type":"text","translatable":true}"#,
            "Hemd",
        ),
        (
            "de",
            r#"{"de":"<p>Hallo <i>Welt</i></p>"}"#,
            r#"{"type":"richText","translatable":true}"#,
            "Hallo Welt",
        ),
        (
            "de",
            r#"{"en":"Shirt","de":"Hemd"}"#,
            r#"{"type":"text"}"#,
            "Shirt, Hemd",
        ),
        (
            "de",
            r#"{"en":"Shirt","de":"Hemd"}"#,
            r#"{"type":"customAttribute"}"#,
            "Hemd",
        ),
        ("en", r#""[\"x\",\"y\"]""#, r#"{"type":"customAttribute"}"#, "x"),
        ("en", r#""Plain""#, r#"{"type":"customAttribute"}"#, "Plain"),
        ("en", r#"1e25"#, r#"{"type":"text"}"#, "1.0E+25"),
        ("en", r#"0.00001"#, r#"{"type":"text"}"#, "1.0E-5"),
        ("en", r#"0.1"#, r#"{"type":"unknownType"}"#, "0.1"),
        ("en", r#"1"#, r#"{"type":"relationBadge","field":"user_id"}"#, "1"),
    ];

    /// `FormatHelper`/`Number::currency` in PHP per locale: 1234567.5, -1234.567, EUR 1234.5, EUR -1234.5,
    /// USD, CHF, GBP, CZK, DKK 1234.5, the date and date-time of 2026-01-05 09:07 and the time of 21:07 and 00:30.
    const LOCALE_CASES: &[(&str, [&str; 13])] = &[
        (
            "de-DE",
            [
                "1.234.567,5",
                "-1.234,57",
                "1.234,50\u{a0}\u{20ac}",
                "-1.234,50\u{a0}\u{20ac}",
                "1.234,50\u{a0}$",
                "1.234,50\u{a0}CHF",
                "1.234,50\u{a0}\u{a3}",
                "1.234,50\u{a0}CZK",
                "1.234,50\u{a0}DKK",
                "05.01.2026",
                "05.01.2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "de-AT",
            [
                "1\u{a0}234\u{a0}567,5",
                "-1\u{a0}234,57",
                "\u{20ac}\u{a0}1.234,50",
                "-\u{20ac}\u{a0}1.234,50",
                "$\u{a0}1.234,50",
                "CHF\u{a0}1.234,50",
                "\u{a3}\u{a0}1.234,50",
                "CZK\u{a0}1.234,50",
                "DKK\u{a0}1.234,50",
                "05.01.2026",
                "05.01.2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "de-CH",
            [
                "1\u{2019}234\u{2019}567.5",
                "-1\u{2019}234.57",
                "EUR\u{a0}1\u{2019}234.50",
                "EUR-1\u{2019}234.50",
                "$\u{a0}1\u{2019}234.50",
                "CHF\u{a0}1\u{2019}234.50",
                "\u{a3}\u{a0}1\u{2019}234.50",
                "CZK\u{a0}1\u{2019}234.50",
                "DKK\u{a0}1\u{2019}234.50",
                "05.01.2026",
                "05.01.2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "en-US",
            [
                "1,234,567.5",
                "-1,234.57",
                "\u{20ac}1,234.50",
                "-\u{20ac}1,234.50",
                "$1,234.50",
                "CHF\u{a0}1,234.50",
                "\u{a3}1,234.50",
                "CZK\u{a0}1,234.50",
                "DKK\u{a0}1,234.50",
                "01/05/2026",
                "01/05/2026 9:07 AM",
                "9:07 PM",
                "12:30 AM",
            ],
        ),
        (
            "en-GB",
            [
                "1,234,567.5",
                "-1,234.57",
                "\u{20ac}1,234.50",
                "-\u{20ac}1,234.50",
                "US$1,234.50",
                "CHF\u{a0}1,234.50",
                "\u{a3}1,234.50",
                "CZK\u{a0}1,234.50",
                "DKK\u{a0}1,234.50",
                "05/01/2026",
                "05/01/2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "en-IE",
            [
                "1,234,567.5",
                "-1,234.57",
                "\u{20ac}1,234.50",
                "-\u{20ac}1,234.50",
                "US$1,234.50",
                "CHF\u{a0}1,234.50",
                "\u{a3}1,234.50",
                "CZK\u{a0}1,234.50",
                "DKK\u{a0}1,234.50",
                "05-01-2026",
                "05-01-2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "fr-FR",
            [
                "1\u{202f}234\u{202f}567,5",
                "-1\u{202f}234,57",
                "1\u{202f}234,50\u{a0}\u{20ac}",
                "-1\u{202f}234,50\u{a0}\u{20ac}",
                "1\u{202f}234,50\u{a0}$US",
                "1\u{202f}234,50\u{a0}CHF",
                "1\u{202f}234,50\u{a0}\u{a3}GB",
                "1\u{202f}234,50\u{a0}CZK",
                "1\u{202f}234,50\u{a0}DKK",
                "05/01/2026",
                "05/01/2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "fr-CH",
            [
                "1\u{202f}234\u{202f}567,5",
                "-1\u{202f}234,57",
                "1\u{202f}234.50\u{a0}\u{20ac}",
                "-1\u{202f}234.50\u{a0}\u{20ac}",
                "1\u{202f}234.50\u{a0}$US",
                "1\u{202f}234.50\u{a0}CHF",
                "1\u{202f}234.50\u{a0}\u{a3}GB",
                "1\u{202f}234.50\u{a0}CZK",
                "1\u{202f}234.50\u{a0}DKK",
                "05.01.2026",
                "05.01.2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "it-IT",
            [
                "1.234.567,5",
                "-1.234,57",
                "1.234,50\u{a0}\u{20ac}",
                "-1.234,50\u{a0}\u{20ac}",
                "1.234,50\u{a0}USD",
                "1.234,50\u{a0}CHF",
                "1.234,50\u{a0}\u{a3}",
                "1.234,50\u{a0}CZK",
                "1.234,50\u{a0}DKK",
                "05/01/2026",
                "05/01/2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "it-CH",
            [
                "1\u{2019}234\u{2019}567.5",
                "-1\u{2019}234.57",
                "\u{20ac}\u{a0}1\u{2019}234.50",
                "\u{20ac}-1\u{2019}234.50",
                "USD\u{a0}1\u{2019}234.50",
                "CHF\u{a0}1\u{2019}234.50",
                "\u{a3}\u{a0}1\u{2019}234.50",
                "CZK\u{a0}1\u{2019}234.50",
                "DKK\u{a0}1\u{2019}234.50",
                "05.01.2026",
                "05.01.2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "nl-NL",
            [
                "1.234.567,5",
                "-1.234,57",
                "\u{20ac}\u{a0}1.234,50",
                "\u{20ac}\u{a0}-1.234,50",
                "US$\u{a0}1.234,50",
                "CHF\u{a0}1.234,50",
                "\u{a3}\u{a0}1.234,50",
                "CZK\u{a0}1.234,50",
                "DKK\u{a0}1.234,50",
                "05-01-2026",
                "05-01-2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "nl-BE",
            [
                "1.234.567,5",
                "-1.234,57",
                "\u{20ac}\u{a0}1.234,50",
                "\u{20ac}\u{a0}-1.234,50",
                "US$\u{a0}1.234,50",
                "CHF\u{a0}1.234,50",
                "\u{a3}\u{a0}1.234,50",
                "CZK\u{a0}1.234,50",
                "DKK\u{a0}1.234,50",
                "05/01/2026",
                "05/01/2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "es-ES",
            [
                "1.234.567,5",
                "-1.234,57",
                "1.234,50\u{a0}\u{20ac}",
                "-1.234,50\u{a0}\u{20ac}",
                "1.234,50\u{a0}US$",
                "1.234,50\u{a0}CHF",
                "1.234,50\u{a0}GBP",
                "1.234,50\u{a0}CZK",
                "1.234,50\u{a0}DKK",
                "05/01/2026",
                "05/01/2026 9:07",
                "21:07",
                "0:30",
            ],
        ),
        (
            "pt-PT",
            [
                "1\u{a0}234\u{a0}567,5",
                "-1\u{a0}234,57",
                "1\u{a0}234,50\u{a0}\u{20ac}",
                "-1\u{a0}234,50\u{a0}\u{20ac}",
                "1\u{a0}234,50\u{a0}US$",
                "1\u{a0}234,50\u{a0}CHF",
                "1\u{a0}234,50\u{a0}\u{a3}",
                "1\u{a0}234,50\u{a0}CZK",
                "1\u{a0}234,50\u{a0}DKK",
                "05/01/2026",
                "05/01/2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "pl-PL",
            [
                "1\u{a0}234\u{a0}567,5",
                "-1\u{a0}234,57",
                "1\u{a0}234,50\u{a0}\u{20ac}",
                "-1\u{a0}234,50\u{a0}\u{20ac}",
                "1\u{a0}234,50\u{a0}USD",
                "1\u{a0}234,50\u{a0}CHF",
                "1\u{a0}234,50\u{a0}GBP",
                "1\u{a0}234,50\u{a0}CZK",
                "1\u{a0}234,50\u{a0}DKK",
                "05.01.2026",
                "05.01.2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "cs-CZ",
            [
                "1\u{a0}234\u{a0}567,5",
                "-1\u{a0}234,57",
                "1\u{a0}234,50\u{a0}\u{20ac}",
                "-1\u{a0}234,50\u{a0}\u{20ac}",
                "1\u{a0}234,50\u{a0}US$",
                "1\u{a0}234,50\u{a0}CHF",
                "1\u{a0}234,50\u{a0}\u{a3}",
                "1\u{a0}234,50\u{a0}K\u{10d}",
                "1\u{a0}234,50\u{a0}DKK",
                "05. 01. 2026",
                "05. 01. 2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "da-DK",
            [
                "1.234.567,5",
                "-1.234,57",
                "1.234,50\u{a0}\u{20ac}",
                "-1.234,50\u{a0}\u{20ac}",
                "1.234,50\u{a0}US$",
                "1.234,50\u{a0}CHF",
                "1.234,50\u{a0}\u{a3}",
                "1.234,50\u{a0}CZK",
                "1.234,50\u{a0}kr.",
                "05.01.2026",
                "05.01.2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "sv-SE",
            [
                "1\u{a0}234\u{a0}567,5",
                "\u{2212}1\u{a0}234,57",
                "1\u{a0}234,50\u{a0}\u{20ac}",
                "\u{2212}1\u{a0}234,50\u{a0}\u{20ac}",
                "1\u{a0}234,50\u{a0}US$",
                "1\u{a0}234,50\u{a0}CHF",
                "1\u{a0}234,50\u{a0}GBP",
                "1\u{a0}234,50\u{a0}CZK",
                "1\u{a0}234,50\u{a0}Dkr",
                "2026-01-05",
                "2026-01-05 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "nb-NO",
            [
                "1\u{a0}234\u{a0}567,5",
                "\u{2212}1\u{a0}234,57",
                "1\u{a0}234,50\u{a0}\u{20ac}",
                "\u{2212}1\u{a0}234,50\u{a0}\u{20ac}",
                "1\u{a0}234,50\u{a0}USD",
                "1\u{a0}234,50\u{a0}CHF",
                "1\u{a0}234,50\u{a0}\u{a3}",
                "1\u{a0}234,50\u{a0}CZK",
                "1\u{a0}234,50\u{a0}DKK",
                "05.01.2026",
                "05.01.2026 09:07",
                "21:07",
                "00:30",
            ],
        ),
        (
            "fi-FI",
            [
                "1\u{a0}234\u{a0}567,5",
                "\u{2212}1\u{a0}234,57",
                "1\u{a0}234,50\u{a0}\u{20ac}",
                "\u{2212}1\u{a0}234,50\u{a0}\u{20ac}",
                "1\u{a0}234,50\u{a0}$",
                "1\u{a0}234,50\u{a0}CHF",
                "1\u{a0}234,50\u{a0}\u{a3}",
                "1\u{a0}234,50\u{a0}CZK",
                "1\u{a0}234,50\u{a0}DKK",
                "5.1.2026",
                "5.1.2026 09.07",
                "21.07",
                "00.30",
            ],
        ),
        (
            "ro-RO",
            [
                "1.234.567,5",
                "-1.234,57",
                "1.234,50\u{a0}EUR",
                "-1.234,50\u{a0}EUR",
                "1.234,50\u{a0}USD",
                "1.234,50\u{a0}CHF",
                "1.234,50\u{a0}GBP",
                "1.234,50\u{a0}CZK",
                "1.234,50\u{a0}DKK",
                "05.01.2026",
                "05.01.2026 9:07",
                "21:07",
                "0:30",
            ],
        ),
        (
            "bg-BG",
            [
                "1\u{a0}234\u{a0}567,5",
                "-1\u{a0}234,57",
                "1\u{a0}234,50\u{a0}\u{20ac}",
                "-1\u{a0}234,50\u{a0}\u{20ac}",
                "1\u{a0}234,50\u{a0}\u{449}.\u{434}.",
                "1\u{a0}234,50\u{a0}CHF",
                "1\u{a0}234,50\u{a0}GBP",
                "1\u{a0}234,50\u{a0}CZK",
                "1\u{a0}234,50\u{a0}DKK",
                "5.01.2026",
                "5.01.2026 9:07",
                "21:07",
                "0:30",
            ],
        ),
    ];

    /// PHP's resolver falls back to the raw id of a `*_id` column without a registered relation.
    fn titles(field: &str, id: &Value) -> Option<String> {
        field.ends_with("_id").then(|| php_string(id))
    }

    #[test]
    fn format_matches_php() {
        i18n::add("noerd/noerd-php", "de", include_str!("../resources/lang/de.json"));

        for (language, value, column, expected) in FORMAT_CASES {
            let value: Value = serde_json::from_str(value).expect("value");
            let column: Map<String, Value> = serde_json::from_str(column).expect("column");
            let formatting = Formatting::for_language(language);
            assert_eq!(
                format(&value, &column, &formatting, &titles),
                *expected,
                "{language} {value} {column:?}"
            );
        }
    }

    #[test]
    fn locales_match_php() {
        for (locale, expected) in LOCALE_CASES {
            let amounts = ["EUR", "USD", "CHF", "GBP", "CZK", "DKK"].map(|code| money(1234.5, code, locale));
            let moment = stamp(&json!("2026-01-05 09:07:00")).expect("stamp");
            let actual = [
                number(1_234_567.5, 2, locale),
                number(-1234.567, 2, locale),
                amounts[0].clone(),
                money(-1234.5, "EUR", locale),
                amounts[1].clone(),
                amounts[2].clone(),
                amounts[3].clone(),
                amounts[4].clone(),
                amounts[5].clone(),
                render(&moment, notation(locale).date),
                date_time(&moment, locale),
                render(
                    &stamp(&json!("2026-01-05 21:07:00")).expect("stamp"),
                    notation(locale).time,
                ),
                render(
                    &stamp(&json!("2026-01-05 00:30:00")).expect("stamp"),
                    notation(locale).time,
                ),
            ];
            assert_eq!(&actual, expected, "{locale}");
        }
    }

    // PHP: Number::format/currency in en-US and de-CH, CHF/USD/DKK negatives in the Swiss, Dutch and Austrian forms.
    #[test]
    fn rounding_and_signs_follow_icu() {
        let numbers = [
            (-0.001, "0"),
            (0.125, "0.12"),
            (0.135, "0.14"),
            (2.675, "2.68"),
            (1e20, "100,000,000,000,000,000,000"),
            (1.005, "1"),
            (-0.5, "-0.5"),
            (12.0, "12"),
        ];
        for (value, expected) in numbers {
            assert_eq!(number(value, 2, "en-US"), expected, "{value}");
        }
        assert_eq!(money(-0.001, "EUR", "en-US"), "€0.00");
        assert_eq!(money(-0.5, "EUR", "en-US"), "-€0.50");
        assert_eq!(money(-1234.5, "USD", "de-CH"), "$-1\u{2019}234.50");
        assert_eq!(money(-1234.5, "CHF", "nl-NL"), "CHF\u{a0}-1.234,50");
        assert_eq!(money(-1234.5, "DKK", "de-AT"), "-DKK\u{a0}1.234,50");
        assert_eq!(money(-1234.5, "CHF", "en-US"), "-CHF\u{a0}1,234.50");
        assert_eq!(money(-1234.5, "USD", "fr-CH"), "-1\u{202f}234.50\u{a0}$US");
    }

    // PHP: (string) of floats with precision=14.
    #[test]
    fn floats_print_as_php() {
        let cases = [
            (1e14, "1.0E+14"),
            (99_999_999_999_999.0, "99999999999999"),
            (123_456_789_012_345.0, "1.2345678901234E+14"),
            (0.0001, "0.0001"),
            (0.1 + 0.2, "0.3"),
            (1.0 / 3.0, "0.33333333333333"),
            (-1.5e-7, "-1.5E-7"),
            (2.5e100, "2.5E+100"),
            (100_000.0, "100000"),
            (-0.0, "-0"),
        ];
        for (value, expected) in cases {
            assert_eq!(php_float(value), expected, "{value}");
        }
    }

    #[test]
    fn badges_know_labels_and_colors() {
        let options = json!([{"value": "active", "label": "Active", "color": "green"}, {"value": 2, "color": "pink"}, {"label": "x"}]);
        assert_eq!(badge_label(&json!("active"), &options), "Active");
        assert_eq!(badge_label(&json!("2"), &options), "2");
        assert_eq!(badge_color(&json!("active"), &options), Some("green"));
        assert_eq!(badge_color(&json!(2), &options), None);
        assert_eq!(badge_color(&json!("x"), &options), None);
    }

    #[test]
    fn structured_cells_have_their_defaults() {
        let colored = colored_text(&json!({"text": "Overdue", "icon": "", "prefix": [" a", "b"]}));
        assert_eq!(
            colored,
            ColoredText {
                text: "Overdue".into(),
                class: String::new(),
                prefix: " a, b".into(),
                prefix_class: String::new(),
                icon: None,
                icon_class: "text-gray-500".into(),
                styled: true,
            }
        );
        assert!(!colored_text(&json!(3)).styled);
        assert_eq!(badge_with_text(&json!({"text": 5})).variant, "primary");
        assert_eq!(
            preview(&json!({"icon": "file", "label": "PDF"})),
            Some(Preview {
                url: None,
                icon: Some("file".into()),
                class: "bg-gray-100 text-gray-500".into(),
                label: "PDF".into(),
            })
        );
        assert_eq!(preview(&json!("")), None);
    }

    #[test]
    fn truthy_reads_like_filter_var() {
        for yes in [
            json!(true),
            json!(1),
            json!("1"),
            json!(" Yes "),
            json!("on"),
            json!("TRUE"),
            json!(1.0),
        ] {
            assert!(truthy(&yes), "{yes}");
        }
        for no in [
            json!(false),
            json!(0),
            json!(2),
            json!("0"),
            json!(""),
            json!(null),
            json!([1]),
            json!("no"),
        ] {
            assert!(!truthy(&no), "{no}");
        }
    }

    #[test]
    fn locales_default_by_language() {
        assert_eq!(default_locale("de"), "de-DE");
        assert_eq!(default_locale("de_ch"), "de-CH");
        assert_eq!(default_locale("no"), "nb-NO");
        assert_eq!(default_locale("xx"), "en-US");
    }
}
