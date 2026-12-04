//! Battle.net Agent discovery and host-side Proton launch.

mod discovery;
pub(crate) mod launch;
mod product_db;
mod products;

pub use discovery::discover;
pub use launch::{execute_launch, plan_launch};
pub use product_db::{ProductInstall, parse_product_db, resolve_windows_path};
pub use products::product_meta;

pub const PROVIDER_ID: &str = super::BATTLENET;
