//! The MCP server (`docs/mcp.md`): an AI client starts it on the user's device and talks to it over
//! stdin and stdout. Every tool is one request to the API with the user's access token, so the
//! API alone decides what the token may do.

mod client;
mod schema;
mod server;
mod tools;

pub use crate::client::{Client, ClientError};
pub use crate::server::Server;
