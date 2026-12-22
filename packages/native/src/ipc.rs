//! What a command reads of a request that carries bytes.

use std::borrow::Cow;

use tauri::ipc::{InvokeBody, Request};

/// The bytes of a request. Android's web view cannot hand over bytes, so there they come as a
/// JSON list of numbers.
pub fn bytes(body: &InvokeBody) -> Result<Cow<'_, [u8]>, String> {
    let list = match body {
        InvokeBody::Raw(bytes) => return Ok(Cow::Borrowed(bytes)),
        InvokeBody::Json(value) => value.as_array(),
    };
    list.and_then(|numbers| {
        let numbers = numbers.iter();
        numbers
            .map(|number| u8::try_from(number.as_u64()?).ok())
            .collect()
    })
    .map(Cow::Owned)
    .ok_or_else(|| "The bytes of the request are missing.".to_owned())
}

pub fn header<'a>(request: &'a Request<'_>, name: &str) -> Option<&'a str> {
    request.headers().get(name)?.to_str().ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_bytes_of_a_desktop_and_of_android() {
        let raw = InvokeBody::Raw(vec![0, 1, 255]);
        assert_eq!(bytes(&raw).unwrap().as_ref(), [0, 1, 255]);
        let list = InvokeBody::Json(json!([0, 1, 255]));
        assert_eq!(bytes(&list).unwrap().as_ref(), [0, 1, 255]);
    }

    #[test]
    fn a_request_without_content_has_no_bytes() {
        let list = InvokeBody::Json(json!([]));
        assert!(bytes(&list).unwrap().is_empty());
    }

    #[test]
    fn refuses_anything_but_bytes() {
        for value in [
            json!({}),
            json!(null),
            json!("text"),
            json!([256]),
            json!([-1]),
            json!([1, "2"]),
        ] {
            assert!(bytes(&InvokeBody::Json(value.clone())).is_err(), "{value}");
        }
    }
}
