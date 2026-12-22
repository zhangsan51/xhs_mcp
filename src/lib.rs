pub mod api;
pub mod auth;
pub mod client;
pub mod mcp;
pub mod models;
pub mod server;
pub mod handlers;
pub mod openapi;
pub mod signature;
pub mod config;

pub use client::XhsClient;
pub use auth::{UserCredentials, CredentialStorage, AuthService};