//! The resources of the setup area (PHP `Resources\Core`).

pub mod languages;
pub mod tenants;

/// Register the core resources.
pub fn register() {
    crate::resources::register(languages::NoerdLanguageResource);
    crate::resources::register(tenants::NoerdTenantResource);
}
