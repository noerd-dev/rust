//! Who may use a screen, by its `apps:` and `access:` keys (PHP `ScreenAccess`).

use serde_json::Value;

pub const ADMIN: &str = "admin";
pub const MEMBERS: &str = "members";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScreenAccess {
    /// The app names in capitals, sorted.
    pub apps: Vec<String>,
    pub admin: bool,
    pub members: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub key: &'static str,
    pub message: &'static str,
}

impl ScreenAccess {
    /// `None` when the file's access keys are wrong or missing: the screen is open to nobody.
    pub fn of(config: &Value) -> Option<Self> {
        if problem(config).is_some() {
            return None;
        }

        let mut apps: Vec<String> = config
            .get("apps")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|app| app.trim().to_uppercase())
            .collect();
        apps.sort();
        apps.dedup();

        let access = config.get("access").and_then(Value::as_str);

        Some(Self { apps, admin: access == Some(ADMIN), members: access == Some(MEMBERS) })
    }
}

pub fn named_in(config: &Value) -> bool {
    config.get("apps").is_some() || config.get("access").is_some()
}

pub fn problem(config: &Value) -> Option<Problem> {
    if !named_in(config) {
        return Some(Problem {
            key: "apps",
            message: "The screen names neither `apps:` nor `access:`: say who may use it. Without one it is open to nobody, on every channel.",
        });
    }

    let apps = config.get("apps");
    if let Some(apps) = apps {
        let valid = apps.as_array().is_some_and(|apps| {
            !apps.is_empty() && apps.iter().all(|app| app.as_str().is_some_and(|app| !app.trim().is_empty()))
        });
        if !valid {
            return Some(Problem { key: "apps", message: "`apps:` is a list of app names." });
        }
    }

    let access = config.get("access");
    if let Some(access) = access
        && !matches!(access.as_str(), Some(ADMIN | MEMBERS))
    {
        return Some(Problem { key: "access", message: "`access:` is `admin` or `members`." });
    }

    if apps.is_some_and(|apps| !apps.is_null()) && access.and_then(Value::as_str) == Some(MEMBERS) {
        return Some(Problem {
            key: "access",
            message: "`access: members` opens the screen to every member, `apps:` narrows it: name one of them.",
        });
    }

    None
}
