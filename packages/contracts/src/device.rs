use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Where the app on a device stands. Only the apps answer this, never the server.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    /// The address of the server, or `null` until the person connects to one.
    pub server: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ConnectRequest {
    pub server: String,
}
