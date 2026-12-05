use std::fmt::Write as _;
use std::path::Path;

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=resources/js/fields/themes");

    // The field themes the client ships: every `themes/{theme}/{element}.vue`
    // and every `themes/{theme}/theme.yml`, so the server picks only elements
    // that exist.
    let root = Path::new("resources/js/fields/themes");
    let mut themes: Vec<_> = std::fs::read_dir(root).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    themes.sort();

    let mut code = String::from("pub(crate) const THEMES: &[(&str, &str, &[&str])] = &[\n");
    for theme in themes {
        let name = theme.file_name().unwrap().to_string_lossy().to_string();
        let yml = theme.join("theme.yml");
        if !yml.exists() {
            continue;
        }
        let mut elements: Vec<String> = std::fs::read_dir(&theme)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_string_lossy().strip_suffix(".vue").map(str::to_owned))
            .collect();
        elements.sort();

        let _ = writeln!(
            code,
            "    ({name:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/resources/js/fields/themes/{name}/theme.yml\")), &{elements:?}),"
        );
    }
    code.push_str("];\n");

    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("themes.rs");
    std::fs::write(out, code).unwrap();
}
