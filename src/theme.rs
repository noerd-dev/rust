//! The field themes of a detail form (`default`, `compact`, `numbered`, …):
//! their `theme.yml` and the elements each ships.
//!
//! The themes belong to the frontend (`@noerd/react`, `fields/themes`).
//! `resources/themes.json` is a copy of the manifest that package ships
//! (`fields/themes/themes.json`), so the crate builds without `node_modules`;
//! copy it again when the host moves to another version of the package.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../resources/themes.json");

/// A theme of the manifest: the text of its `theme.yml` and its elements.
#[derive(Deserialize)]
struct ManifestTheme {
    config: String,
    elements: Vec<String>,
}

pub const FALLBACK: &str = "default";

const DEFAULT_CONTROL: &str = "w-full border rounded-lg block appearance-none text-base sm:text-sm py-2 h-10 leading-[1.375rem] ps-3 pe-3 bg-white text-zinc-700 placeholder-zinc-400 shadow-xs border-zinc-200 border-b-zinc-300/80 focus:outline-none focus:ring-2 focus:ring-brand-border focus:ring-offset-2 disabled:text-zinc-500 disabled:bg-zinc-50 disabled:shadow-none";

#[derive(Clone, Debug)]
pub struct Theme {
    pub name: &'static str,
    pub text_only: bool,
    pub grid_classes: String,
    pub full_width_rows: bool,
    pub numbers_rows: bool,
    pub spacer_class: String,
    pub control_classes: String,
    pub table_classes: String,
    pub head_cell_classes: String,
    pub cell_classes: String,
    pub row_classes: String,
    pub section_padding: String,
    pub totals_padding: String,
    pub control_size: String,
    pub button_classes: Option<String>,
    elements: Vec<String>,
}

static REGISTRY: LazyLock<HashMap<&'static str, Theme>> = LazyLock::new(|| {
    let manifest: HashMap<String, ManifestTheme> = serde_json::from_str(MANIFEST).expect("resources/themes.json is the themes manifest of @noerd/react");

    manifest
        .into_iter()
        .map(|(name, ManifestTheme { config, elements })| {
            // The themes live as long as the process: their names are handed out as `&'static str`.
            let name: &'static str = Box::leak(name.into_boxed_str());
            let config: Value = serde_yaml::from_str(&config).unwrap_or(Value::Null);
            let text = |key: &str, default: &str| config.get(key).and_then(Value::as_str).unwrap_or(default).to_owned();
            let flag = |key: &str| config.get(key).and_then(Value::as_bool).unwrap_or(false);

            let theme = Theme {
                name,
                text_only: flag("textOnly"),
                grid_classes: text("gridClasses", "pt-4 gap-6"),
                full_width_rows: flag("fullWidthRows"),
                numbers_rows: flag("numbersRows"),
                spacer_class: text("spacerClass", "h-16"),
                control_classes: text("controlClasses", DEFAULT_CONTROL),
                table_classes: text("tableClasses", "table table-sm w-full"),
                head_cell_classes: text("headCellClasses", "pr-3 pb-1"),
                cell_classes: text("cellClasses", "pr-3 pt-2 align-middle"),
                row_classes: text("rowClasses", "w-full"),
                section_padding: text("sectionPadding", "py-8"),
                totals_padding: text("totalsPadding", "pt-6"),
                control_size: text("controlSize", "md"),
                button_classes: config.get("buttonClasses").and_then(Value::as_str).map(str::to_owned),
                elements,
            };

            (name, theme)
        })
        .collect()
});

/// The theme $name, the default one when no such theme exists.
pub fn get(name: Option<&str>) -> &'static Theme {
    name.and_then(|name| REGISTRY.get(name)).unwrap_or_else(|| &REGISTRY[FALLBACK])
}

/// The theme a layout names (`theme: compact`), normalized.
pub fn of_layout(layout: &Value) -> &'static str {
    get(layout.get("theme").and_then(Value::as_str)).name
}

/// `themes::{theme}.{element}` of the first theme of $theme and `default` that
/// ships $element.
pub fn resolve_element(element: &str, theme: &str) -> Option<String> {
    [theme, FALLBACK]
        .into_iter()
        .find(|candidate| get(Some(candidate)).name == *candidate && get(Some(candidate)).elements.iter().any(|shipped| shipped == element))
        .map(|candidate| format!("themes::{candidate}.{element}"))
}

impl Theme {
    /// What a position table and the page chrome style with (`positions.theme`).
    pub fn positions(&self) -> Value {
        let text_height = self
            .control_classes
            .split_whitespace()
            .find(|class| class.strip_prefix("h-").is_some_and(|size| size.chars().all(|c| c.is_ascii_digit())))
            .unwrap_or("h-10");

        json!({
            "name": self.name,
            "numbersRows": self.numbers_rows,
            "controlClasses": self.control_classes,
            "controlSize": self.control_size,
            "buttonClasses": self.button_classes,
            "cellClasses": self.cell_classes,
            "rowClasses": self.row_classes,
            "tableClasses": self.table_classes,
            "headCellClasses": self.head_cell_classes,
            "sectionPadding": self.section_padding,
            "totalsPadding": self.totals_padding,
            "textHeight": text_height,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    #[test]
    fn the_manifest_carries_the_themes_and_their_elements() {
        assert_eq!(get(Some("compact")).name, "compact");
        assert_eq!(get(Some("no-such-theme")).name, FALLBACK);
        assert_eq!(get(Some("compact")).control_size, "sm");
        assert_eq!(resolve_element("input", "compact").as_deref(), Some("themes::compact.input"));
        // An element the theme does not ship comes from the default theme.
        assert_eq!(resolve_element("input", "settings").as_deref(), Some("themes::default.input"));
        assert_eq!(resolve_element("no-such-element", "compact"), None);
    }

    /// The manifest of the installed `@noerd/react`, looked up from $start upwards.
    fn installed_manifest(start: &Path) -> Option<PathBuf> {
        start.ancestors().map(|folder| folder.join("node_modules/@noerd/react/fields/themes/themes.json")).find(|path| path.is_file())
    }

    /// `resources/themes.json` is a copy: it has to be the manifest of the
    /// `@noerd/react` the host installed. Without an installed package (the crate
    /// alone, a Rust-only CI job) there is nothing to compare with.
    #[test]
    fn the_manifest_is_the_one_of_the_installed_frontend() {
        let installed = std::env::current_dir()
            .ok()
            .and_then(|folder| installed_manifest(&folder))
            .or_else(|| installed_manifest(Path::new(env!("CARGO_MANIFEST_DIR"))));

        let Some(installed) = installed else {
            eprintln!("@noerd/react is not installed: resources/themes.json was not compared");
            return;
        };

        let shipped = std::fs::read_to_string(&installed).unwrap();

        assert!(MANIFEST == shipped, "resources/themes.json differs from {}: copy it again", installed.display());
    }
}
