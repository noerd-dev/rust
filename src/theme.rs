//! The field themes of a detail form (`default`, `compact`, `numbered`, …):
//! their `theme.yml` and the elements each ships.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Value, json};

include!(concat!(env!("OUT_DIR"), "/themes.rs"));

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
    elements: &'static [&'static str],
}

static REGISTRY: LazyLock<HashMap<&'static str, Theme>> = LazyLock::new(|| {
    THEMES
        .iter()
        .map(|(name, yml, elements)| {
            let config: Value = serde_yaml::from_str(yml).unwrap_or(Value::Null);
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

            (*name, theme)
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
        .find(|candidate| get(Some(candidate)).name == *candidate && get(Some(candidate)).elements.contains(&element))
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
