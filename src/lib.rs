//! noerd for Laravel for Rust: the server half of `@noerd/vue`.
//!
//! Every route renders a real Inertia page (`noerd/Apps`,
//! `customer/CustomersList`, …) with presented props, as `noerd/php` does:
//! the shell, a list, a detail. Lists and details are driven by the YAML app
//! configs (`app-configs/{app}/…`).

pub mod app_config;
pub mod app_configs;
pub mod auth;
pub mod config;
pub mod detail;
pub mod fields;
pub mod list;
pub mod resource;
pub mod ctx;
pub mod errors;
pub mod format;
pub mod home;
pub mod i18n;
pub mod link;
pub mod models;
pub mod provision;
mod provider;
pub mod routes;
pub mod shared;
pub mod shell;
pub mod table;
pub mod tenancy;
pub mod theme;

pub use ctx::Ctx;
pub use models::NoerdUser;
pub use provider::NoerdServiceProvider;
pub use shared::{root_view, shared_props};

/// An error with an HTTP status and a message.
pub fn error(status: u16, message: impl Into<String>) -> laravel::Error {
    laravel::Error::new(status, std::io::Error::other(message.into()))
}
