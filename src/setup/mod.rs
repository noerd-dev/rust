//! The resources of the setup area (PHP `Resources\Core`).

pub mod collections;
pub mod language_switch;
pub mod languages;
pub mod tenants;
pub mod user_pages;
pub mod users;

/// Register the core resources.
pub fn register() {
    crate::resources::register(languages::NoerdLanguageResource);
    crate::resources::register(tenants::NoerdTenantResource);
    crate::resources::register(users::NoerdUserResource);
    users::register_picklists();
    crate::resources::register(collections::NoerdCollectionEntryResource);
}
