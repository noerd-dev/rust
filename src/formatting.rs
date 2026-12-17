//! Who reads a page and in which notation (PHP `FormatHelper::locale`, `Locales`, `CurrencyHelper`,
//! `NoerdLanguage::selectedCode`): the locale of numbers and dates, the tenant currency and its ICU notation.

use laravel::db::{self, col};
use serde::Serialize;

use crate::Ctx;
use crate::cells::{Formatting, default_locale};
use crate::models::NoerdSettings;

/// The session key of the language translatable values are edited in (PHP `NoerdLanguage::SESSION_KEY`).
pub const SELECTED_LANGUAGE: &str = "selectedLanguage";

/// The locales noerd formats in (PHP `Locales::SUPPORTED`).
pub const SUPPORTED_LOCALES: [&str; 22] = [
    "de-DE", "de-AT", "de-CH", "en-US", "en-GB", "en-IE", "fr-FR", "fr-CH", "it-IT", "it-CH", "nl-NL", "nl-BE",
    "es-ES", "pt-PT", "pl-PL", "cs-CZ", "da-DK", "sv-SE", "nb-NO", "fi-FI", "ro-RO", "bg-BG",
];

pub const DEFAULT_LOCALE: &str = "en-US";

/// ISO 4217 code and English name (PHP `CurrencyHelper::CURRENCIES`).
pub const CURRENCIES: [(&str, &str); 6] = [
    ("EUR", "Euro"),
    ("USD", "US Dollar"),
    ("GBP", "British Pound"),
    ("CHF", "Swiss Franc"),
    ("CZK", "Czech Koruna"),
    ("DKK", "Danish Krone"),
];

pub const DEFAULT_CURRENCY: &str = "EUR";

/// `de_de` / `de-de` is `de-DE`; anything without a region stays as given, in lower case (PHP `Locales::normalize`).
pub fn normalize_locale(locale: &str) -> String {
    let locale = locale.trim();
    match locale.split_once(['-', '_']) {
        Some((language, region)) if !region.is_empty() => {
            format!("{}-{}", language.to_lowercase(), region.to_uppercase())
        }
        Some((language, _)) => language.to_lowercase(),
        None => locale.to_lowercase(),
    }
}

/// PHP `Locales::isSupported`.
pub fn is_supported(locale: Option<&str>) -> bool {
    locale.is_some_and(|locale| SUPPORTED_LOCALES.contains(&normalize_locale(locale).as_str()))
}

/// The supported locale of a language (`de` is `de-DE`), else `en-US` (PHP `Locales::defaultFor`).
pub fn default_for(language: Option<&str>) -> String {
    match language {
        Some(language) if !language.trim().is_empty() => default_locale(language).to_owned(),
        _ => DEFAULT_LOCALE.to_owned(),
    }
}

/// $locale normalised while it is supported.
fn supported(locale: Option<&str>) -> Option<String> {
    is_supported(locale).then(|| normalize_locale(locale.unwrap_or_default()))
}

/// The settings a tenant has stored; `None` without a tenant or a row (PHP `NoerdSettings::forTenant`, read only).
pub async fn settings_for(tenant_id: Option<i64>) -> laravel::Result<Option<NoerdSettings>> {
    match tenant_id {
        Some(tenant_id) => NoerdSettings::first_where(NoerdSettings::tenant_id.eq(tenant_id)).await,
        None => Ok(None),
    }
}

/// The document locale of a tenant, independent of the reader (PHP `FormatHelper::tenantLocale`); $language is
/// `app()->getLocale()`.
pub async fn tenant_locale(tenant_id: Option<i64>, language: &str) -> laravel::Result<String> {
    let settings = settings_for(tenant_id).await?;
    Ok(tenant_locale_of(settings.as_ref().and_then(|settings| settings.locale.as_deref()), language))
}

fn tenant_locale_of(settings_locale: Option<&str>, language: &str) -> String {
    supported(settings_locale).unwrap_or_else(|| default_for(Some(language)))
}

/// The reader's locale (PHP `FormatHelper::locale($tenantId)`): their `format_locale`, else the tenant locale.
/// $tenant_id `None` is the tenant the request works in.
pub async fn locale(ctx: &Ctx, tenant_id: Option<i64>) -> laravel::Result<String> {
    if let Some(user) = &ctx.user {
        let format_locale = user.stored_settings().await?.and_then(|settings| settings.format_locale);
        if let Some(locale) = supported(format_locale.as_deref()) {
            return Ok(locale);
        }
    }

    tenant_locale(tenant_id.or_else(|| ctx.tenant_id()), &ctx.locale).await
}

/// The tenant currency (PHP `CurrencyHelper::codeForTenant`): the setting while it is known, else `EUR`
/// (`config('noerd.currency.default')`, which noerd sets to `EUR` and reads from no environment variable).
pub async fn currency_for_tenant(tenant_id: Option<i64>) -> laravel::Result<String> {
    Ok(currency_of(settings_for(tenant_id).await?.as_ref().map(|settings| settings.currency.as_str())))
}

fn currency_of(settings_currency: Option<&str>) -> String {
    settings_currency
        .filter(|code| CURRENCIES.iter().any(|(known, _)| known == code))
        .unwrap_or(DEFAULT_CURRENCY)
        .to_owned()
}

/// How an amount is written (PHP `CurrencyHelper::configForTenant`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CurrencyConfig {
    pub code: String,
    pub symbol: String,
    pub decimal_separator: String,
    pub thousands_separator: String,
    /// `before` or `after`.
    pub symbol_position: &'static str,
}

/// The ICU notation of $code in $locale (PHP `CurrencyHelper::icuConfig`), for the supported locales and
/// currencies; an unknown locale reads as `en-US`, an unknown currency shows its code.
pub fn currency_config(code: &str, locale: &str) -> CurrencyConfig {
    let locale = normalize_locale(locale);
    let row = ICU
        .iter()
        .find(|row| row.0 == locale)
        .or_else(|| ICU.iter().find(|row| row.0 == DEFAULT_LOCALE))
        .expect("en-US is known");
    let symbol = CURRENCIES.iter().position(|(known, _)| *known == code).map_or(code, |index| row.4[index]);

    CurrencyConfig {
        code: code.to_owned(),
        symbol: symbol.to_owned(),
        decimal_separator: row.1.to_owned(),
        thousands_separator: row.2.to_owned(),
        symbol_position: if row.3 { "after" } else { "before" },
    }
}

/// The notation of the tenant currency (PHP `CurrencyHelper::configForTenant($tenantId, $locale)`); $locale
/// `None` is the reader's locale.
pub async fn config_for_tenant(ctx: &Ctx, tenant_id: Option<i64>, locale: Option<&str>) -> laravel::Result<CurrencyConfig> {
    let tenant = tenant_id.or_else(|| ctx.tenant_id());
    let code = currency_for_tenant(tenant).await?;
    let locale = match locale {
        Some(locale) => locale.to_owned(),
        None => self::locale(ctx, tenant_id).await?,
    };

    Ok(currency_config(&code, &locale))
}

/// The tenant's default language, `en` without one (PHP `NoerdLanguage::defaultCode`).
pub async fn default_language_code(tenant_id: Option<i64>) -> laravel::Result<String> {
    let Some(tenant_id) = tenant_id else {
        return Ok("en".to_owned());
    };
    let code: Option<String> = db::table("noerd_languages")
        .filter(col("tenant_id").eq(tenant_id) & col("is_default").eq(true))
        .order_by("id")
        .value("code")
        .await?;

    Ok(code.unwrap_or_else(|| "en".to_owned()))
}

/// The language the setup screens edit: the session choice, else the default (PHP `NoerdLanguage::selectedCode`).
pub async fn selected_language_code(ctx: &Ctx) -> laravel::Result<String> {
    match ctx.session.get::<String>(SELECTED_LANGUAGE) {
        Some(code) => Ok(code),
        None => default_language_code(ctx.tenant_id()).await,
    }
}

/// The formatting of the request's reader (see [`Formatting`]).
pub async fn of(ctx: &Ctx) -> laravel::Result<Formatting> {
    let tenant_id = ctx.tenant_id();
    let settings = settings_for(tenant_id).await?;
    let format_locale = match &ctx.user {
        Some(user) => user.stored_settings().await?.and_then(|settings| settings.format_locale),
        None => None,
    };

    Ok(Formatting {
        language: ctx.locale.clone(),
        content_language: ctx.session.get::<String>(SELECTED_LANGUAGE).unwrap_or_else(|| ctx.locale.clone()),
        locale: supported(format_locale.as_deref())
            .unwrap_or_else(|| tenant_locale_of(settings.as_ref().and_then(|settings| settings.locale.as_deref()), &ctx.locale)),
        currency: currency_of(settings.as_ref().map(|settings| settings.currency.as_str())),
    })
}

const NBSP: &str = "\u{a0}";
const NNBSP: &str = "\u{202f}";
const APOSTROPHE: &str = "\u{2019}";

/// Locale, monetary decimal and grouping separator, symbol after the amount, and the symbols of EUR, USD, GBP,
/// CHF, CZK and DKK — as ICU yields them to PHP's `icuConfig` (dots and apostrophes are stripped from a symbol).
type IcuRow = (&'static str, &'static str, &'static str, bool, [&'static str; 6]);

#[rustfmt::skip]
static ICU: [IcuRow; 22] = [
    ("de-DE", ",", ".", true, ["€", "$", "£", "CHF", "CZK", "DKK"]),
    ("de-AT", ",", ".", false, ["€", "$", "£", "CHF", "CZK", "DKK"]),
    ("de-CH", ".", APOSTROPHE, false, ["EUR", "$", "£", "CHF", "CZK", "DKK"]),
    ("en-US", ".", ",", false, ["€", "$", "£", "CHF", "CZK", "DKK"]),
    ("en-GB", ".", ",", false, ["€", "US$", "£", "CHF", "CZK", "DKK"]),
    ("en-IE", ".", ",", false, ["€", "US$", "£", "CHF", "CZK", "DKK"]),
    ("fr-FR", ",", NNBSP, true, ["€", "$US", "£GB", "CHF", "CZK", "DKK"]),
    ("fr-CH", ".", NNBSP, true, ["€", "$US", "£GB", "CHF", "CZK", "DKK"]),
    ("it-IT", ",", ".", true, ["€", "USD", "£", "CHF", "CZK", "DKK"]),
    ("it-CH", ".", APOSTROPHE, false, ["€", "USD", "£", "CHF", "CZK", "DKK"]),
    ("nl-NL", ",", ".", false, ["€", "US$", "£", "CHF", "CZK", "DKK"]),
    ("nl-BE", ",", ".", false, ["€", "US$", "£", "CHF", "CZK", "DKK"]),
    ("es-ES", ",", ".", true, ["€", "US$", "GBP", "CHF", "CZK", "DKK"]),
    ("pt-PT", ",", NBSP, true, ["€", "US$", "£", "CHF", "CZK", "DKK"]),
    ("pl-PL", ",", NBSP, true, ["€", "USD", "GBP", "CHF", "CZK", "DKK"]),
    ("cs-CZ", ",", NBSP, true, ["€", "US$", "£", "CHF", "Kč", "DKK"]),
    ("da-DK", ",", ".", true, ["€", "US$", "£", "CHF", "CZK", "kr"]),
    ("sv-SE", ",", NBSP, true, ["€", "US$", "GBP", "CHF", "CZK", "Dkr"]),
    ("nb-NO", ",", NBSP, true, ["€", "USD", "£", "CHF", "CZK", "DKK"]),
    ("fi-FI", ",", NBSP, true, ["€", "$", "£", "CHF", "CZK", "DKK"]),
    ("ro-RO", ",", ".", true, ["EUR", "USD", "GBP", "CHF", "CZK", "DKK"]),
    ("bg-BG", ",", NBSP, true, ["€", "щд", "GBP", "CHF", "CZK", "DKK"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// `CurrencyHelper::icuConfig` for every supported locale and currency, as PHP (intl/ICU) printed it:
    /// locale, code, symbol, decimal separator, thousands separator, position.
    #[rustfmt::skip]
    const PHP_ICU: [(&str, &str, &str, &str, &str, &str); 132] = [
        ("de-DE", "EUR", "€", ",", ".", "after"),
        ("de-DE", "USD", "$", ",", ".", "after"),
        ("de-DE", "GBP", "£", ",", ".", "after"),
        ("de-DE", "CHF", "CHF", ",", ".", "after"),
        ("de-DE", "CZK", "CZK", ",", ".", "after"),
        ("de-DE", "DKK", "DKK", ",", ".", "after"),
        ("de-AT", "EUR", "€", ",", ".", "before"),
        ("de-AT", "USD", "$", ",", ".", "before"),
        ("de-AT", "GBP", "£", ",", ".", "before"),
        ("de-AT", "CHF", "CHF", ",", ".", "before"),
        ("de-AT", "CZK", "CZK", ",", ".", "before"),
        ("de-AT", "DKK", "DKK", ",", ".", "before"),
        ("de-CH", "EUR", "EUR", ".", "\u{2019}", "before"),
        ("de-CH", "USD", "$", ".", "\u{2019}", "before"),
        ("de-CH", "GBP", "£", ".", "\u{2019}", "before"),
        ("de-CH", "CHF", "CHF", ".", "\u{2019}", "before"),
        ("de-CH", "CZK", "CZK", ".", "\u{2019}", "before"),
        ("de-CH", "DKK", "DKK", ".", "\u{2019}", "before"),
        ("en-US", "EUR", "€", ".", ",", "before"),
        ("en-US", "USD", "$", ".", ",", "before"),
        ("en-US", "GBP", "£", ".", ",", "before"),
        ("en-US", "CHF", "CHF", ".", ",", "before"),
        ("en-US", "CZK", "CZK", ".", ",", "before"),
        ("en-US", "DKK", "DKK", ".", ",", "before"),
        ("en-GB", "EUR", "€", ".", ",", "before"),
        ("en-GB", "USD", "US$", ".", ",", "before"),
        ("en-GB", "GBP", "£", ".", ",", "before"),
        ("en-GB", "CHF", "CHF", ".", ",", "before"),
        ("en-GB", "CZK", "CZK", ".", ",", "before"),
        ("en-GB", "DKK", "DKK", ".", ",", "before"),
        ("en-IE", "EUR", "€", ".", ",", "before"),
        ("en-IE", "USD", "US$", ".", ",", "before"),
        ("en-IE", "GBP", "£", ".", ",", "before"),
        ("en-IE", "CHF", "CHF", ".", ",", "before"),
        ("en-IE", "CZK", "CZK", ".", ",", "before"),
        ("en-IE", "DKK", "DKK", ".", ",", "before"),
        ("fr-FR", "EUR", "€", ",", "\u{202f}", "after"),
        ("fr-FR", "USD", "$US", ",", "\u{202f}", "after"),
        ("fr-FR", "GBP", "£GB", ",", "\u{202f}", "after"),
        ("fr-FR", "CHF", "CHF", ",", "\u{202f}", "after"),
        ("fr-FR", "CZK", "CZK", ",", "\u{202f}", "after"),
        ("fr-FR", "DKK", "DKK", ",", "\u{202f}", "after"),
        ("fr-CH", "EUR", "€", ".", "\u{202f}", "after"),
        ("fr-CH", "USD", "$US", ".", "\u{202f}", "after"),
        ("fr-CH", "GBP", "£GB", ".", "\u{202f}", "after"),
        ("fr-CH", "CHF", "CHF", ".", "\u{202f}", "after"),
        ("fr-CH", "CZK", "CZK", ".", "\u{202f}", "after"),
        ("fr-CH", "DKK", "DKK", ".", "\u{202f}", "after"),
        ("it-IT", "EUR", "€", ",", ".", "after"),
        ("it-IT", "USD", "USD", ",", ".", "after"),
        ("it-IT", "GBP", "£", ",", ".", "after"),
        ("it-IT", "CHF", "CHF", ",", ".", "after"),
        ("it-IT", "CZK", "CZK", ",", ".", "after"),
        ("it-IT", "DKK", "DKK", ",", ".", "after"),
        ("it-CH", "EUR", "€", ".", "\u{2019}", "before"),
        ("it-CH", "USD", "USD", ".", "\u{2019}", "before"),
        ("it-CH", "GBP", "£", ".", "\u{2019}", "before"),
        ("it-CH", "CHF", "CHF", ".", "\u{2019}", "before"),
        ("it-CH", "CZK", "CZK", ".", "\u{2019}", "before"),
        ("it-CH", "DKK", "DKK", ".", "\u{2019}", "before"),
        ("nl-NL", "EUR", "€", ",", ".", "before"),
        ("nl-NL", "USD", "US$", ",", ".", "before"),
        ("nl-NL", "GBP", "£", ",", ".", "before"),
        ("nl-NL", "CHF", "CHF", ",", ".", "before"),
        ("nl-NL", "CZK", "CZK", ",", ".", "before"),
        ("nl-NL", "DKK", "DKK", ",", ".", "before"),
        ("nl-BE", "EUR", "€", ",", ".", "before"),
        ("nl-BE", "USD", "US$", ",", ".", "before"),
        ("nl-BE", "GBP", "£", ",", ".", "before"),
        ("nl-BE", "CHF", "CHF", ",", ".", "before"),
        ("nl-BE", "CZK", "CZK", ",", ".", "before"),
        ("nl-BE", "DKK", "DKK", ",", ".", "before"),
        ("es-ES", "EUR", "€", ",", ".", "after"),
        ("es-ES", "USD", "US$", ",", ".", "after"),
        ("es-ES", "GBP", "GBP", ",", ".", "after"),
        ("es-ES", "CHF", "CHF", ",", ".", "after"),
        ("es-ES", "CZK", "CZK", ",", ".", "after"),
        ("es-ES", "DKK", "DKK", ",", ".", "after"),
        ("pt-PT", "EUR", "€", ",", "\u{a0}", "after"),
        ("pt-PT", "USD", "US$", ",", "\u{a0}", "after"),
        ("pt-PT", "GBP", "£", ",", "\u{a0}", "after"),
        ("pt-PT", "CHF", "CHF", ",", "\u{a0}", "after"),
        ("pt-PT", "CZK", "CZK", ",", "\u{a0}", "after"),
        ("pt-PT", "DKK", "DKK", ",", "\u{a0}", "after"),
        ("pl-PL", "EUR", "€", ",", "\u{a0}", "after"),
        ("pl-PL", "USD", "USD", ",", "\u{a0}", "after"),
        ("pl-PL", "GBP", "GBP", ",", "\u{a0}", "after"),
        ("pl-PL", "CHF", "CHF", ",", "\u{a0}", "after"),
        ("pl-PL", "CZK", "CZK", ",", "\u{a0}", "after"),
        ("pl-PL", "DKK", "DKK", ",", "\u{a0}", "after"),
        ("cs-CZ", "EUR", "€", ",", "\u{a0}", "after"),
        ("cs-CZ", "USD", "US$", ",", "\u{a0}", "after"),
        ("cs-CZ", "GBP", "£", ",", "\u{a0}", "after"),
        ("cs-CZ", "CHF", "CHF", ",", "\u{a0}", "after"),
        ("cs-CZ", "CZK", "Kč", ",", "\u{a0}", "after"),
        ("cs-CZ", "DKK", "DKK", ",", "\u{a0}", "after"),
        ("da-DK", "EUR", "€", ",", ".", "after"),
        ("da-DK", "USD", "US$", ",", ".", "after"),
        ("da-DK", "GBP", "£", ",", ".", "after"),
        ("da-DK", "CHF", "CHF", ",", ".", "after"),
        ("da-DK", "CZK", "CZK", ",", ".", "after"),
        ("da-DK", "DKK", "kr", ",", ".", "after"),
        ("sv-SE", "EUR", "€", ",", "\u{a0}", "after"),
        ("sv-SE", "USD", "US$", ",", "\u{a0}", "after"),
        ("sv-SE", "GBP", "GBP", ",", "\u{a0}", "after"),
        ("sv-SE", "CHF", "CHF", ",", "\u{a0}", "after"),
        ("sv-SE", "CZK", "CZK", ",", "\u{a0}", "after"),
        ("sv-SE", "DKK", "Dkr", ",", "\u{a0}", "after"),
        ("nb-NO", "EUR", "€", ",", "\u{a0}", "after"),
        ("nb-NO", "USD", "USD", ",", "\u{a0}", "after"),
        ("nb-NO", "GBP", "£", ",", "\u{a0}", "after"),
        ("nb-NO", "CHF", "CHF", ",", "\u{a0}", "after"),
        ("nb-NO", "CZK", "CZK", ",", "\u{a0}", "after"),
        ("nb-NO", "DKK", "DKK", ",", "\u{a0}", "after"),
        ("fi-FI", "EUR", "€", ",", "\u{a0}", "after"),
        ("fi-FI", "USD", "$", ",", "\u{a0}", "after"),
        ("fi-FI", "GBP", "£", ",", "\u{a0}", "after"),
        ("fi-FI", "CHF", "CHF", ",", "\u{a0}", "after"),
        ("fi-FI", "CZK", "CZK", ",", "\u{a0}", "after"),
        ("fi-FI", "DKK", "DKK", ",", "\u{a0}", "after"),
        ("ro-RO", "EUR", "EUR", ",", ".", "after"),
        ("ro-RO", "USD", "USD", ",", ".", "after"),
        ("ro-RO", "GBP", "GBP", ",", ".", "after"),
        ("ro-RO", "CHF", "CHF", ",", ".", "after"),
        ("ro-RO", "CZK", "CZK", ",", ".", "after"),
        ("ro-RO", "DKK", "DKK", ",", ".", "after"),
        ("bg-BG", "EUR", "€", ",", "\u{a0}", "after"),
        ("bg-BG", "USD", "щд", ",", "\u{a0}", "after"),
        ("bg-BG", "GBP", "GBP", ",", "\u{a0}", "after"),
        ("bg-BG", "CHF", "CHF", ",", "\u{a0}", "after"),
        ("bg-BG", "CZK", "CZK", ",", "\u{a0}", "after"),
        ("bg-BG", "DKK", "DKK", ",", "\u{a0}", "after"),
    ];

    #[test]
    fn formatting_currency_config_matches_php_for_every_locale_and_currency() {
        for (locale, code, symbol, decimal, thousands, position) in PHP_ICU {
            let config = currency_config(code, locale);
            assert_eq!(
                (config.code.as_str(), config.symbol.as_str(), config.decimal_separator.as_str()),
                (code, symbol, decimal),
                "{locale} {code}"
            );
            assert_eq!((config.thousands_separator.as_str(), config.symbol_position), (thousands, position), "{locale} {code}");
        }
        assert_eq!(PHP_ICU.len(), SUPPORTED_LOCALES.len() * CURRENCIES.len());
    }

    #[test]
    fn formatting_icu_table_covers_the_supported_locales() {
        let locales: Vec<&str> = ICU.iter().map(|row| row.0).collect();
        assert_eq!(locales, SUPPORTED_LOCALES);
    }

    #[test]
    fn formatting_locales_match_php() {
        // [input, isSupported, normalize, defaultFor] from PHP `Locales`.
        let cases = [
            ("de", false, "de", "de-DE"),
            ("DE_de", true, "de-DE", "de-DE"),
            (" en_gb ", true, "en-GB", "en-GB"),
            ("de-", false, "de", "de-DE"),
            ("xx-YY", false, "xx-YY", "en-US"),
            ("no", false, "no", "nb-NO"),
            ("en-AU", false, "en-AU", "en-US"),
            ("", false, "", "en-US"),
        ];
        for (input, is, normalized, default) in cases {
            assert_eq!(is_supported(Some(input)), is, "{input}");
            assert_eq!(normalize_locale(input), normalized, "{input}");
            assert_eq!(default_for(Some(input)), default, "{input}");
        }
        assert!(!is_supported(None));
        assert_eq!(default_for(None), "en-US");
    }

    #[test]
    fn formatting_tenant_locale_and_currency_fall_back_as_php() {
        assert_eq!(tenant_locale_of(Some("de_at"), "en"), "de-AT");
        assert_eq!(tenant_locale_of(Some("en-AU"), "de"), "de-DE");
        assert_eq!(tenant_locale_of(None, "fr"), "fr-FR");
        assert_eq!(currency_of(Some("CHF")), "CHF");
        assert_eq!(currency_of(Some("JPY")), "EUR");
        assert_eq!(currency_of(Some("")), "EUR");
        assert_eq!(currency_of(None), "EUR");
    }
}
