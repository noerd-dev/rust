//! The resources of the setup area (PHP `Resources\Core`).

pub mod languages;

/// Register the core resources.
pub fn register() {
    crate::resources::register(languages::NoerdLanguageResource);
}
