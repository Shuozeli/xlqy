use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use super::*;
use crate::fbs::xlqy::ops::dashboard as fb;
use crate::report::Status;
use crate::store::Store;

fn app(web_dir: &Path) -> Arc<App> {
    Arc::new(App {
        store: Mutex::new(Store::in_memory().unwrap()),
        status: Mutex::new(Status::default()),
        web_dir: web_dir.to_path_buf(),
        tz_offset_minutes: 480,
        chart_days: 30,
        collector: None,
        collecting: tokio::sync::Mutex::new(()),
    })
}

fn web_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("assets")).unwrap();
    std::fs::write(dir.path().join("index.html"), "<!doctype html><title>玩家活跃</title>").unwrap();
    std::fs::write(dir.path().join("assets/app-1a2b.js"), "console.log(1)").unwrap();
    std::fs::write(dir.path().join("data.json"), "{}").unwrap();
    std::fs::write(dir.path().join(".env"), "SECRET=1").unwrap();
    dir
}

async fn send(app: Arc<App>, method: Method, uri: &str) -> (StatusCode, String, String, Vec<u8>) {
    let response = router(app).oneshot(Request::builder().method(method).uri(uri).body(Body::empty()).unwrap()).await.unwrap();
    let header = |name| response.headers().get(name).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    let (kind, cache) = (header(header::CONTENT_TYPE), header(header::CACHE_CONTROL));
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, kind, cache, body)
}

#[tokio::test]
async fn report_is_a_flatbuffers_report_that_is_never_cached() {
    // Arrange
    let dir = web_dir();
    // Act
    let (status, kind, cache, body) = send(app(dir.path()), Method::GET, "/api/report").await;
    // Assert
    assert_eq!((status, kind.as_str(), cache.as_str()), (StatusCode::OK, REPORT_TYPE, "no-store"));
    assert!(fb::report_buffer_has_identifier(&body));
    assert!(fb::root_as_report(&body).is_ok());
}

#[tokio::test]
async fn refresh_without_a_collector_answers_the_report() {
    // Arrange
    let dir = web_dir();
    // Act
    let (status, kind, _, body) = send(app(dir.path()), Method::POST, "/api/refresh").await;
    // Assert
    assert_eq!((status, kind.as_str()), (StatusCode::OK, REPORT_TYPE));
    assert!(fb::report_buffer_has_identifier(&body));
}

#[tokio::test]
async fn page_and_hashed_assets_are_served_with_their_types() {
    // Arrange
    let dir = web_dir();
    // Act
    let index = send(app(dir.path()), Method::GET, "/").await;
    let script = send(app(dir.path()), Method::GET, "/assets/app-1a2b.js").await;
    // Assert
    assert_eq!((index.0, index.1.as_str(), index.2.as_str()), (StatusCode::OK, "text/html; charset=utf-8", "no-cache"));
    assert_eq!((script.0, script.1.as_str()), (StatusCode::OK, "text/javascript; charset=utf-8"));
    assert!(script.2.contains("immutable"));
}

#[tokio::test]
async fn json_hidden_and_outside_files_are_never_served() {
    // Arrange
    let dir = web_dir();
    // Act
    let mut answers = Vec::new();
    for uri in ["/data.json", "/.env", "/../Cargo.toml", "/assets/../data.json", "/assets/%2e%2e/data.json", "/missing.js"] {
        answers.push((uri, send(app(dir.path()), Method::GET, uri).await));
    }
    // Assert
    for (uri, (status, kind, _, _)) in answers {
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert!(!kind.contains("json"), "{uri}: {kind}");
    }
}

#[test]
fn only_the_page_file_types_have_a_content_type() {
    // Act
    let types: Vec<_> = ["a.html", "a.js", "a.css", "a.json", "a.map", "a.webmanifest", "a"].map(content_type).to_vec();
    // Assert
    assert_eq!(types[..3].iter().filter(|t| t.is_some()).count(), 3);
    assert!(types[3..].iter().all(Option::is_none));
}
