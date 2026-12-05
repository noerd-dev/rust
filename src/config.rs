//! The `noerd` options of the installation, from the environment
//! (PHP `config/noerd.php`).

fn flag(key: &str, default: bool) -> bool {
    std::env::var(key).map_or(default, |value| matches!(value.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

/// Whether the installation runs several tenants (`noerd.tenants.multiple`).
pub fn tenants_multiple() -> bool {
    flag("NOERD_MULTIPLE_TENANTS", true)
}

/// Whether administrators may create tenants (`noerd.features.new_tenant`).
pub fn new_tenant() -> bool {
    flag("NOERD_FEATURE_NEW_TENANT", true)
}

/// A boolean option by its config key, as navigation YAML names it.
pub fn enabled(key: &str) -> bool {
    match key {
        "noerd.tenants.multiple" => tenants_multiple(),
        "noerd.features.new_tenant" => new_tenant(),
        other => flag(&format!("NOERD_{}", other.trim_start_matches("noerd.").replace('.', "_").to_uppercase()), false),
    }
}
