//! Persistence: Postgres client, environment parsing, migrations, seed, and the `sqlx`
//! implementations of the repository traits defined in `networthdb-core`.
//!
//! Startup and manual commands share the embedded migrations. Seed data stays separate.

pub mod client;
pub mod config;
pub mod env;
pub mod operations;
pub mod repositories;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod types;

pub use crate::client::{create_pool, ping};
pub use crate::env::{Env, EnvError, EnvParser};
pub use crate::types::{DbConfig, DbPool, DbSsl, ReadonlyConfig};
