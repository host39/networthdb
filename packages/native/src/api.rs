//! The one way from the page to everything else: an HTTP request as a command.

use bytes::Bytes;
use http::{Method, Request, Uri, header};
use http_body_util::BodyExt;
use networthdb_device::Device;
use tauri::State;
use tauri::ipc::{InvokeBody, Request as Invocation, Response};

const METHOD: &str = "x-method";
const PATH: &str = "x-path";
const TYPE: &str = "x-type";

/// Answers with the status as two bytes (big endian), then the length of the content type as one
/// byte, the content type, and the body. A command cannot answer with headers.
#[tauri::command]
pub async fn api(
    device: State<'_, Device>,
    invocation: Invocation<'_>,
) -> Result<Response, String> {
    let request = read(&invocation)?;
    let response = device.handle(request).await;
    let status = response.status().as_u16();
    let kind = response.headers().get(header::CONTENT_TYPE);
    let kind = kind.map_or(&b""[..], |kind| kind.as_bytes());
    let length = u8::try_from(kind.len()).map_err(|error| error.to_string())?;
    let mut answer = status.to_be_bytes().to_vec();
    answer.push(length);
    answer.extend_from_slice(kind);
    let body = response.into_body().collect().await;
    answer.extend_from_slice(&body.map_err(|error| error.to_string())?.to_bytes());
    Ok(Response::new(answer))
}

fn read(invocation: &Invocation<'_>) -> Result<Request<Bytes>, String> {
    let InvokeBody::Raw(body) = invocation.body() else {
        return Err("The body of the request is missing.".to_owned());
    };
    let headers = invocation.headers();
    let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    let method: Method = text(METHOD)
        .and_then(|method| method.parse().ok())
        .ok_or("The method of the request is missing.")?;
    let path: Uri = text(PATH)
        .filter(|path| path.starts_with('/'))
        .and_then(|path| path.parse().ok())
        .ok_or("The path of the request is missing.")?;
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = headers.get(header::AUTHORIZATION) {
        request = request.header(header::AUTHORIZATION, token);
    }
    // Tauri keeps `Content-Type` for itself.
    if let Some(kind) = headers.get(TYPE) {
        request = request.header(header::CONTENT_TYPE, kind);
    }
    request
        .body(body.clone().into())
        .map_err(|error| error.to_string())
}
