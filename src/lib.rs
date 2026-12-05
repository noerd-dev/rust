//! noerd for Laravel for Rust: the server half of the noerd Vue frontend.
//!
//! Every noerd page is a [screen](screens): the client renders it by name
//! from the payload the server sends. Lists and details are driven by the
//! YAML app configs and a [`Resource`](resource::Resource).

pub mod app_config;
pub mod config;
pub mod console;
mod auth;
pub mod detail;
pub mod fields;
pub mod format;
pub mod i18n;
pub mod impersonation;
pub mod list;
pub mod modal;
pub mod models;
pub mod presenter;
mod provider;
pub mod relation_box;
pub mod resource;
pub mod screens;
pub mod setup;
pub mod table;
mod shared;
mod shell;
pub mod theme;
pub mod tenancy;

pub use models::NoerdUser;
pub use provider::NoerdServiceProvider;
pub use shared::shared_props;

pub const LOGIN_PATH: &str = "/noerd/login";
pub const HOME_PATH: &str = "/noerd/apps";

/// An error with an HTTP status and a message.
pub fn error(status: u16, message: impl Into<String>) -> laravel::Error {
    laravel::Error::new(status, std::io::Error::other(message.into()))
}
