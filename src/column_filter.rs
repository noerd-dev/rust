//! Excel-style column filters (`>0`, `<=10`, `rot`) of a list (PHP `ColumnFilterParser`). Every function returns
//! the condition to pass to `query.filter(..)`, or `None` when the input filters nothing; the typed value is
//! always a binding, never SQL text.

use laravel::db::{self, Builder, Condition, col};

/// A filter input split into its comparison operator and the value behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    /// `>=`, `<=`, `!=`, `=`, `>` or `<` (`<>` reads as `!=`); `None` without an operator.
    pub op: Option<&'static str>,
    pub value: String,
}

const OPERATORS: [&str; 7] = [">=", "<=", "!=", "<>", "=", ">", "<"];

/// The types whose column is compared with `''` as well as with `NULL` when asked for empty values.
const NON_STRING_TYPES: [&str; 6] = ["number", "currency", "date", "datetime", "bool", "boolCheck"];

/// Split `raw` into an operator and its value, as `/^\s*(>=|<=|!=|<>|=|>|<)\s*(.*)$/u` does.
pub fn parse(raw: &str) -> Parsed {
    let rest = raw.trim_start();
    let operator = OPERATORS
        .iter()
        .find_map(|op| rest.strip_prefix(op).map(|value| (*op, value)));

    match operator.and_then(|(op, value)| single_line(value.trim_start()).map(|value| (op, value))) {
        Some((op, value)) => Parsed {
            op: Some(if op == "<>" { "!=" } else { op }),
            value: mb_trim(value).to_owned(),
        },
        None => Parsed {
            op: None,
            value: mb_trim(raw).to_owned(),
        },
    }
}

/// `(.*)$` matches no line break, except one that ends the input.
fn single_line(value: &str) -> Option<&str> {
    let value = value.strip_suffix('\n').unwrap_or(value);
    (!value.contains('\n')).then_some(value)
}

/// A bare `=` asks for empty values (`Some(true)`), a bare `!=` or `<>` for set ones (`Some(false)`).
pub fn emptiness(raw: &str) -> Option<bool> {
    match mb_trim(raw) {
        "=" => Some(true),
        "!=" | "<>" => Some(false),
        _ => None,
    }
}

/// The condition the filter input `raw` puts on the column `field` of the list column type `ty`.
pub fn apply(field: &str, ty: &str, raw: &str) -> Option<Condition> {
    if mb_trim(raw).is_empty() {
        return None;
    }

    if let Some(want_empty) = emptiness(raw) {
        return Some(apply_emptiness(field, ty, want_empty));
    }

    match ty {
        "bool" | "boolCheck" => apply_bool(field, raw),
        "number" | "currency" => apply_number(field, raw),
        "date" | "datetime" => apply_date(field, raw),
        "badge" | "select" => Some(col(field).eq(mb_trim(raw))),
        _ => apply_text(field, raw),
    }
}

/// `field` contains `value` literally: `%` and `_` match only themselves.
pub fn apply_like_contains(field: &str, value: &str) -> Condition {
    col(field).contains(value)
}

/// The rows of `table` that belong to the outer row: `key` of the related table equals `parent_key` of the outer
/// query (qualify both, `customer_addresses.customer_id` and `customers.id`). Add the related model's scopes, such
/// as its tenant, before passing the query to [`apply_relation`].
pub fn related(table: &str, key: &str, parent_key: &str) -> Builder {
    db::table(table).filter(col(parent_key).eq(col(key)))
}

/// The filter of a column of a related record (Eloquent `whereHas`): `related` is the correlated query of
/// [`related`]. "Empty" includes rows without a related record at all.
pub fn apply_relation<M>(related: Builder<M>, field: &str, ty: &str, raw: &str) -> Condition {
    match emptiness(raw) {
        None => db::exists(related.filter(apply(field, ty, raw))),
        Some(true) => !db::exists(related.filter(apply_not_empty(field, ty))),
        Some(false) => db::exists(related.filter(apply_not_empty(field, ty))),
    }
}

/// `field` holds a value: not `NULL` and, for string-like targets, not `''`.
pub fn apply_not_empty(field: &str, ty: &str) -> Condition {
    let set = col(field).is_not_null();
    if compares_empty_string(field, ty) {
        set & col(field).ne("")
    } else {
        set
    }
}

fn apply_emptiness(field: &str, ty: &str, want_empty: bool) -> Condition {
    if !want_empty {
        return apply_not_empty(field, ty);
    }

    if compares_empty_string(field, ty) {
        col(field).is_null() | col(field).eq("")
    } else {
        col(field).is_null()
    }
}

/// Comparing a MySQL DATE column with `''` is not portable, so only string-like targets are.
fn compares_empty_string(field: &str, ty: &str) -> bool {
    field.contains("->") || !NON_STRING_TYPES.contains(&ty)
}

fn apply_bool(field: &str, raw: &str) -> Option<Condition> {
    match mb_trim(raw) {
        "1" => Some(col(field).eq(true)),
        "0" => Some(col(field).eq(false)),
        _ => None,
    }
}

fn apply_number(field: &str, raw: &str) -> Option<Condition> {
    let Parsed { op, value } = parse(raw);
    let number = php_float(&value.replace(',', "."))?;

    // A whole number binds as an integer, as PHP does: SQLite compares a JSON number only with a number.
    Some(if number.fract() == 0.0 && number.abs() < 9.2e18 {
        compare(col(field), op, number as i64)
    } else {
        compare(col(field), op, number)
    })
}

fn apply_date(field: &str, raw: &str) -> Option<Condition> {
    let Parsed { op, value } = parse(raw);
    let date = parse_date(&value)?;

    Some(compare(col(field).date(), op, date))
}

fn apply_text(field: &str, raw: &str) -> Option<Condition> {
    let Parsed { op, value } = parse(raw);
    if value.is_empty() {
        return None;
    }

    match op {
        None => Some(apply_like_contains(field, &value)),
        Some(op) => Some(compare(col(field), Some(op), value)),
    }
}

fn compare(column: db::Expr, op: Option<&str>, value: impl db::IntoExpr) -> Condition {
    match op.unwrap_or("=") {
        ">=" => column.ge(value),
        "<=" => column.le(value),
        "!=" => column.ne(value),
        ">" => column.gt(value),
        "<" => column.lt(value),
        _ => column.eq(value),
    }
}

/// The number in `text` when PHP's `is_numeric` accepts it.
fn php_float(text: &str) -> Option<f64> {
    let trimmed = text.trim_start_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}']);
    let trimmed = trimmed.trim_end_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}']);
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

/// The date `value` names (`Y-m-d`), as Carbon reads it: `d.m.Y`, `Y-m-d`, `Y/m/d` or `m/d/Y`, an optional time
/// after it; an out-of-range day or month rolls over (`31.02.2026` is `2026-03-03`).
fn parse_date(value: &str) -> Option<String> {
    if value.is_empty() {
        return None;
    }

    if let Some([day, month, year]) = numbers(value, '.', [2, 2, 4]).filter(|_| value.len() <= 10) {
        return Some(civil_date(year, month, day));
    }

    let (date, time) = value
        .split_once([' ', 'T'])
        .map_or((value, None), |(date, time)| (date, Some(time)));
    if time.is_some_and(|time| !is_time(time)) {
        return None;
    }

    let [year, month, day] = numbers(date, '-', [4, 2, 2])
        .filter(|[year, ..]| date.find('-') == Some(4) && *year >= 0)
        .or_else(|| numbers(date, '/', [4, 2, 2]).filter(|_| date.find('/') == Some(4)))
        .or_else(|| {
            numbers(date, '/', [2, 2, 4])
                .filter(|[month, ..]| (1..=12).contains(month))
                .map(|[m, d, y]| [y, m, d])
        })?;

    ((0..=12).contains(&month) && (0..=31).contains(&day)).then(|| civil_date(year, month, day))
}

/// Three numbers separated by `separator`, each with at most `widths` digits.
fn numbers(text: &str, separator: char, widths: [usize; 3]) -> Option<[i64; 3]> {
    let parts: Vec<&str> = text.split(separator).collect();
    let [a, b, c] = parts.as_slice() else {
        return None;
    };

    let mut values = [0; 3];
    for (index, (part, width)) in [a, b, c].into_iter().zip(widths).enumerate() {
        if part.is_empty() || part.len() > width || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        values[index] = part.parse().ok()?;
    }

    // Only the year of `d.m.Y` and `Y-m-d` has exactly four digits.
    (widths
        .iter()
        .zip([a, b, c])
        .all(|(width, part)| *width != 4 || part.len() == 4))
    .then_some(values)
}

/// `HH:MM`, `HH:MM:SS` with an optional fraction and zone (`Z`, `+02:00`).
fn is_time(time: &str) -> bool {
    let time = time.trim_end_matches('Z');
    let time = time.split_once(['+', '-']).map_or(time, |(time, _)| time);
    let time = time.split_once('.').map_or(time, |(time, _)| time);
    let parts: Vec<&str> = time.split(':').collect();

    (2..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|part| (1..=2).contains(&part.len()) && part.chars().all(|c| c.is_ascii_digit()))
        && parts[0].parse::<u32>().is_ok_and(|hour| hour < 24)
        && parts[1..]
            .iter()
            .all(|part| part.parse::<u32>().is_ok_and(|value| value < 60))
}

/// `year-month-day` with month and day rolled over, as PHP's `DateTime` does.
fn civil_date(year: i64, month: i64, day: i64) -> String {
    let months = year * 12 + month - 1;
    let days = days_from_civil(months.div_euclid(12), months.rem_euclid(12) + 1, 1) + day - 1;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// PHP's `mb_trim`: Unicode white space and NUL at both ends.
fn mb_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || c == '\0' || c == '\u{180e}')
}

#[cfg(test)]
mod tests {
    use laravel::config::database::{ConnectionConfig, Database};
    use laravel::db::{DatabaseManager, IntoCondition, Value};

    use super::*;

    /// The MySQL text and bindings of `select * from customers` filtered by `condition`.
    fn sql(condition: impl IntoCondition) -> (String, Vec<Value<'static>>) {
        let connection = DatabaseManager::new(&Database::default(), "/tmp")
            .connect(ConnectionConfig::new("mysql://root@127.0.0.1/unused"))
            .expect("connection");
        let sql = connection.table("customers").filter(condition).to_sql().expect("sql");
        (sql.text().to_owned(), sql.bindings().to_vec())
    }

    fn filtered(field: &str, ty: &str, raw: &str) -> (String, Vec<Value<'static>>) {
        sql(apply(field, ty, raw))
    }

    fn text(field: &str, ty: &str, raw: &str) -> String {
        filtered(field, ty, raw).0
    }

    fn assert_binds(field: &str, ty: &str, raw: &str, expected: impl Into<Value<'static>>) {
        let expected: Value<'static> = expected.into();
        assert_eq!(filtered(field, ty, raw).1, vec![expected], "{raw}");
    }

    #[test]
    fn parse_splits_operator_and_value() {
        assert_eq!(
            parse(" >= 5 "),
            Parsed {
                op: Some(">="),
                value: "5".into()
            }
        );
        assert_eq!(
            parse("<>Ott"),
            Parsed {
                op: Some("!="),
                value: "Ott".into()
            }
        );
        assert_eq!(
            parse("rot"),
            Parsed {
                op: None,
                value: "rot".into()
            }
        );
        assert_eq!(
            parse("=a\n"),
            Parsed {
                op: Some("="),
                value: "a".into()
            }
        );
        assert_eq!(
            parse("=a\nb"),
            Parsed {
                op: None,
                value: "=a\nb".into()
            }
        );
        assert_eq!(
            parse("\u{a0}<\u{2003}x"),
            Parsed {
                op: Some("<"),
                value: "x".into()
            }
        );
    }

    #[test]
    fn emptiness_reads_bare_operators() {
        assert_eq!(emptiness(" = "), Some(true));
        assert_eq!(emptiness("<>"), Some(false));
        assert_eq!(emptiness("!="), Some(false));
        assert_eq!(emptiness("=x"), None);
    }

    // PHP: select * from `customers` where `name` = 'Ott'
    #[test]
    fn text_compares_with_an_operator() {
        assert_eq!(
            text("name", "text", "=Ott"),
            "select * from `customers` where `name` = ?"
        );
        assert_binds("name", "text", "=Ott", "Ott");
        assert_eq!(text("name", "text", "!=Ott"), text("name", "text", "<>Ott"));
        assert!(
            text("name", "text", "!=Ott").contains("`name` <> ?")
                || text("name", "text", "!=Ott").contains("`name` != ?")
        );
        assert_eq!(
            text("name", "text", ">= M"),
            "select * from `customers` where `name` >= ?"
        );
        assert_binds("name", "text", ">= M", "M");
    }

    // PHP: `name` like '%50!%!_x!!%' escape '!' — the same literal match with laravel-rust's own escape.
    #[test]
    fn text_without_operator_contains_literally() {
        let (sql, bindings) = filtered("name", "text", "50%_x!");
        assert!(
            sql.starts_with("select * from `customers` where `name` like ?"),
            "{sql}"
        );
        let expected: Value<'static> = r"%50\%\_x!%".into();
        assert_eq!(bindings, vec![expected]);
        assert!(text("customers.name", "text", "ott").contains("`customers`.`name` like ?"));
        assert!(text("options->x", "text", "a").contains("json_extract(`options`"));
    }

    #[test]
    fn blank_or_bare_operator_filters_nothing() {
        assert!(apply("name", "text", "  ").is_none());
        assert!(apply("name", "text", ">").is_none());
        assert!(apply("id", "number", "abc").is_none());
        assert!(apply("created_at", "date", "foo").is_none());
        assert!(apply("active", "bool", "yes").is_none());
    }

    // PHP: (`name` is null or `name` = '') / `name` is not null and `name` != ''
    #[test]
    fn emptiness_of_strings_includes_the_empty_string() {
        assert_eq!(
            text("name", "text", "="),
            "select * from `customers` where `name` is null or `name` = ?"
        );
        let combined = sql(col("id").gt(1) & apply("name", "text", "=").expect("filter")).0;
        assert_eq!(
            combined,
            "select * from `customers` where `id` > ? and (`name` is null or `name` = ?)"
        );
        assert_binds("name", "text", "=", "");
        assert_eq!(
            text("name", "text", "!="),
            "select * from `customers` where `name` is not null and `name` <> ?"
        );
        assert_eq!(
            text("status", "badge", "="),
            "select * from `customers` where `status` is null or `status` = ?"
        );
        let json = "json_extract(`options`, '$.\"x\"')";
        assert_eq!(
            text("options->x", "number", "="),
            format!(
                "select * from `customers` where ({json} is null or json_type({json}) = json_type('null')) or json_unquote({json}) = ?"
            ),
        );
    }

    // PHP: `id` is null / `created_at` is null / `active` is not null
    #[test]
    fn emptiness_of_other_types_is_null() {
        assert_eq!(
            text("id", "number", "="),
            "select * from `customers` where `id` is null"
        );
        assert_eq!(
            text("id", "number", "<>"),
            "select * from `customers` where `id` is not null"
        );
        assert_eq!(
            text("created_at", "date", "="),
            "select * from `customers` where `created_at` is null"
        );
        assert_eq!(
            text("active", "bool", "!="),
            "select * from `customers` where `active` is not null"
        );
    }

    // PHP: `id` > 5 / `id` <= 2.5 / `id` = 1000 / `id` = -3
    #[test]
    fn numbers_compare_as_numbers() {
        assert_eq!(text("id", "number", ">5"), "select * from `customers` where `id` > ?");
        assert_binds("id", "number", ">5", 5_i64);
        assert_binds("id", "number", "<=2,5", 2.5);
        assert_binds("id", "number", "=1e3", 1000_i64);
        assert_binds("id", "currency", "-3.0", -3_i64);
        assert!(apply("id", "number", "1.234,5").is_none());
    }

    // PHP: date(`created_at`) >= '2026-02-01' / = '2026-03-03'
    #[test]
    fn dates_compare_the_date_part() {
        assert_eq!(
            text("created_at", "date", ">=01.02.2026"),
            "select * from `customers` where date(`created_at`) >= ?"
        );
        assert_binds("created_at", "date", ">=01.02.2026", "2026-02-01");
        assert_binds("created_at", "date", "2026-01-15", "2026-01-15");
        assert_binds("created_at", "datetime", "<15.1.2026", "2026-01-15");
        assert_binds("created_at", "date", "31.02.2026", "2026-03-03");
    }

    #[test]
    fn dates_follow_carbon() {
        let cases = [
            ("0.0.2026", Some("2025-11-30")),
            ("32.1.2026", Some("2026-02-01")),
            ("1.13.2026", Some("2027-01-01")),
            ("2026-02-31", Some("2026-03-03")),
            ("2026-13-01", None),
            ("2026-1-5", Some("2026-01-05")),
            ("2026-00-10", Some("2025-12-10")),
            ("2026-01-00", Some("2025-12-31")),
            ("2026/01/15", Some("2026-01-15")),
            ("01/15/2026", Some("2026-01-15")),
            ("2026-01-15 10:00", Some("2026-01-15")),
            ("2026-01-15T10:00:00Z", Some("2026-01-15")),
            ("2026-01-15 25:00", None),
        ];
        for (input, expected) in cases {
            assert_eq!(parse_date(input).as_deref(), expected, "{input}");
        }
    }

    // PHP: `active` = 1 / `active` = 0; badges match exactly: `status` = '=Ott' / 'open'
    #[test]
    fn bools_and_badges_match_exactly() {
        assert_eq!(
            text("active", "bool", "1"),
            "select * from `customers` where `active` = ?"
        );
        assert_binds("active", "bool", "1", true);
        assert_binds("active", "boolCheck", "0", false);
        assert_binds("status", "badge", "=Ott", "=Ott");
        assert_binds("status", "select", " open ", "open");
    }

    // PHP: exists (select * from `customer_addresses` where `customers`.`id` = `customer_addresses`.`customer_id`
    // and `city` = 'x' …) / not exists (… `city` is not null and `city` != '' …)
    #[test]
    fn relations_filter_through_exists() {
        let addresses = || related("customer_addresses", "customer_addresses.customer_id", "customers.id");
        let exists = "select * from `customers` where exists (select * from `customer_addresses` where `customers`.`id` = `customer_addresses`.`customer_id`";

        assert_eq!(
            sql(apply_relation(addresses(), "city", "text", "=x")).0,
            format!("{exists} and `city` = ?)")
        );
        assert_eq!(
            sql(apply_relation(addresses(), "city", "text", "=")).0,
            exists.replace("where exists", "where not exists") + " and `city` is not null and `city` <> ?)",
        );
        assert_eq!(
            sql(apply_relation(addresses(), "city", "text", "!=")).0,
            format!("{exists} and `city` is not null and `city` <> ?)")
        );
        assert_eq!(
            sql(apply_relation(addresses(), "city", "text", ">3")).0,
            format!("{exists} and `city` > ?)")
        );
        assert_eq!(
            sql(apply_relation(addresses(), "city", "number", ">x")).0,
            format!("{exists})")
        );
    }
}
