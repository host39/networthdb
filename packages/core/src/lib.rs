//! Domain layer: entities, services, repository ports, and shared errors.
//!
//! Each business domain lives under `src/domains/<name>/`.
//! See `docs/adr/001-domain-driven-design.md` for the layout and workflow.
//!
//! This crate must not depend on HTTP, database, or logging implementations.

pub mod domains;
pub mod ports;
pub mod shared;

pub use crate::ports::clock::{Clock, SystemClock};
pub use crate::ports::logger::LogLevel;
pub use crate::ports::secrets::SecretBox;
pub use crate::shared::constants::DEFAULT_PAGE_SIZE;
pub use crate::shared::errors::{BoxError, Context, DomainError, DomainResult};
pub use crate::shared::types::{Environment, PaginatedResult, PaginationOptions, UserId};
