//! noerd for Laravel for Rust: the server half of `@noerd/react`.
//!
//! Every route renders a real Inertia page (`noerd/Apps`,
//! `customer/CustomersList`, …) with presented props, as `noerd/php` does:
//! the shell, a list, a detail. Lists and details are driven by the YAML app
//! configs (`app-configs/{app}/…`).

pub mod access;
pub mod api;
pub mod app_configs;
pub mod auth;
pub mod cells;
pub mod column_filter;
pub mod config;
pub mod custom_pages;
pub mod counts;
pub mod dashboard_widgets;
pub mod ctx;
pub mod dashboards;
pub mod dialogs;
pub mod errors;
pub mod events;
pub mod field_types;
pub mod format;
pub mod formatting;
pub mod frame;
pub mod home;
pub mod i18n;
pub mod impersonation;
pub mod link;
pub mod list_filter;
pub mod middleware;
pub mod models;
pub mod picklists;
pub mod presenters;
pub mod profile;
pub mod provision;
mod provider;
pub mod registry;
pub mod relation_fields;
pub mod resources;
pub mod screens;
pub mod settings;
pub mod setup;
pub mod routes;
pub mod screen_access;
pub mod shared;
pub mod shell;
pub mod table;
pub mod tenancy;
pub mod validation;
pub mod theme;

pub use ctx::Ctx;
pub use models::NoerdUser;
pub use provider::NoerdServiceProvider;
pub use shared::{root_view, shared_props};

/// An error with an HTTP status and a message.
pub fn error(status: u16, message: impl Into<String>) -> laravel::Error {
    laravel::Error::new(status, std::io::Error::other(message.into()))
}
