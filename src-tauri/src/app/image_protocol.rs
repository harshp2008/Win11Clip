//! `w11cimg://`: the history's pictures for the list's rows, read from the image store only
//! when a row shows them (Win11Clip B59: the history sent to the popup holds no pictures).

use tauri::http::{header, Response, StatusCode};
use win11clip_lib::image_store::Store;

/// The scheme; the popup asks for `convertFileSrc(name, SCHEME)`.
pub(crate) const SCHEME: &str = "w11cimg";

/// The file `path` (`/<name>`) asks for. Only store names are served.
pub(crate) fn respond(store: &Store, path: &str) -> Response<Vec<u8>> {
    let found = store.read(path.trim_start_matches('/'));
    let (status, body) = match found {
        Ok(bytes) => (StatusCode::OK, bytes),
        Err(_) => (StatusCode::NOT_FOUND, Vec::new()),
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    if status == StatusCode::OK {
        headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("image/png"),
        );
        // A store file is never rewritten with another picture.
        headers.insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("max-age=86400, immutable"),
        );
    }
    response
}
