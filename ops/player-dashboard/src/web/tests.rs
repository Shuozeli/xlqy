use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use super::*;
use crate::fbs::xlqy::ops::dashboard as fb;
use crate::store::Store;

fn app(web_dir: &Path) -> Arc<App> {
    Arc::new(App::new(Store::in_memory().unwrap(), web_dir.to_path_buf(), 480, 30, None, 10).unwrap())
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

fn with_character(app: &App) {
    let poll = crate::store::Poll {
        characters: vec![crate::store::Character {
            account: "acct-a".into(),
            name: "甲侠客".into(),
            revision: 1,
            level: Some(12),
            saved_at_ms: Some(1),
            ..Default::default()
        }],
        accounts_total: Some(1),
        ..Default::default()
    };
    let kill = LogEntry {
        account: "acct-a".into(),
        character: "甲侠客".into(),
        seq: 1,
        at_ms: 1,
        category: "Combat".into(),
        kind: "Kill".into(),
        subject: "小妖".into(),
        quantity: 12,
        ..Default::default()
    };
    let mut store = app.store.lock().unwrap();
    store.apply_poll(&poll).unwrap();
    store.add_log(&[kill]).unwrap();
}

#[test]
fn a_page_of_entries_never_splits_one_moment() {
    // Arrange
    let entries = |times: &[i64]| times.iter().map(|&at_ms| LogEntry { at_ms, ..LogEntry::default() }).collect::<Vec<_>>();
    let (mut last, mut split, mut one_moment) = (entries(&[9, 8]), entries(&[9, 8, 8]), entries(&[8, 8, 8]));
    // Act
    let next = [cut_page(&mut last, 2), cut_page(&mut split, 2), cut_page(&mut one_moment, 2)];
    // Assert
    assert_eq!(next, [0, 9, 8]);
    assert_eq!([last.len(), split.len(), one_moment.len()], [2, 1, 2]);
}

#[tokio::test]
async fn player_detail_is_a_flatbuffers_body_with_its_own_identifier() {
    // Arrange
    let dir = web_dir();
    let app = app(dir.path());
    with_character(&app);
    // Act
    let (status, kind, cache, body) =
        send(app, Method::GET, "/api/player/acct-a/%E7%94%B2%E4%BE%A0%E5%AE%A2?category=Combat").await;
    // Assert
    assert_eq!((status, kind.as_str(), cache.as_str()), (StatusCode::OK, REPORT_TYPE, "no-store"));
    assert!(flatbuffers::buffer_has_identifier(&body, crate::report::DETAIL_IDENTIFIER, false));
    let detail = flatbuffers::root::<fb::PlayerDetail>(&body).unwrap();
    assert_eq!(detail.entries().unwrap().get(0).text(), Some("击败了小妖，经验+12"));
}

#[tokio::test]
async fn unknown_player_is_not_found() {
    // Arrange
    let dir = web_dir();
    // Act
    let (status, kind, _, _) = send(app(dir.path()), Method::GET, "/api/player/acct-a/nobody").await;
    // Assert
    assert_eq!((status, kind.as_str()), (StatusCode::NOT_FOUND, "text/plain; charset=utf-8"));
}

#[test]
fn websocket_origin_must_be_the_host_it_was_sent_to() {
    // Arrange
    let headers = |origin: Option<&str>| {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_static("ops-host.example.test:9993"));
        if let Some(origin) = origin {
            h.insert(header::ORIGIN, HeaderValue::from_str(origin).unwrap());
        }
        h
    };
    // Act
    let verdicts = [
        same_origin(&headers(Some("http://ops-host.example.test:9993"))),
        same_origin(&headers(None)),
        same_origin(&headers(Some("https://evil.example.test"))),
        same_origin(&headers(Some("http://ops-host.example.test:9994"))),
        same_origin(&headers(Some("null"))),
    ];
    // Assert
    assert_eq!(verdicts, [true, true, false, false, false]);
}

async fn serve(app: Arc<App>) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router(app)).await.unwrap() });
    addr
}

async fn next_binary(
    socket: &mut tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
) -> Vec<u8> {
    use futures_util::StreamExt;
    loop {
        let message = tokio::time::timeout(Duration::from_secs(5), socket.next()).await.unwrap().unwrap().unwrap();
        match message {
            tokio_tungstenite::tungstenite::Message::Binary(bytes) => return bytes.to_vec(),
            tokio_tungstenite::tungstenite::Message::Text(text) => panic!("text frame: {text}"),
            _ => {}
        }
    }
}

#[tokio::test]
async fn live_socket_sends_a_report_at_once_and_after_each_change() {
    // Arrange
    let dir = web_dir();
    let app = app(dir.path());
    let addr = serve(app.clone()).await;
    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/api/live")).await.unwrap();
    let first = next_binary(&mut socket).await;
    // Act
    with_character(&app);
    app.bump();
    let second = next_binary(&mut socket).await;
    // Assert
    assert!(fb::report_buffer_has_identifier(&first));
    let (a, b) = (fb::root_as_report(&first).unwrap(), fb::root_as_report(&second).unwrap());
    assert_eq!((a.version(), b.version()), (0, 1));
    assert_eq!(b.feed().unwrap().len(), 1);
}

#[tokio::test]
async fn live_socket_refuses_another_origin() {
    // Arrange
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let dir = web_dir();
    let addr = serve(app(dir.path())).await;
    let mut request = format!("ws://{addr}/api/live").into_client_request().unwrap();
    request.headers_mut().insert(header::ORIGIN, HeaderValue::from_static("https://evil.example.test"));
    // Act
    let result = tokio_tungstenite::connect_async(request).await;
    // Assert
    match result {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => assert_eq!(response.status(), StatusCode::FORBIDDEN),
        other => panic!("expected 403, got {other:?}"),
    }
}

// ---- feedback ----------------------------------------------------------------

const HOST: &str = "ops-host.example.test:9993";

fn with_feedback(app: &App) {
    let report = crate::feedback::Report {
        source: feedback::GAME,
        id: 7,
        at_ms: 1000,
        account: "acct-a".into(),
        character: "甲侠客".into(),
        level: 60,
        map: "杭州城".into(),
        x: 1,
        y: 2,
        text: "卡住了".into(),
        details: String::new(),
    };
    let read = crate::feedback::Read { reports: vec![report], total: 1 };
    app.feedback.lock().unwrap().apply(Ok(Some(read)), true, 1);
}

fn change(source: &str, id: u64, state: u8, note: &str) -> Vec<u8> {
    let mut fbb = flatbuffers::FlatBufferBuilder::new();
    let (source, note) = (fbb.create_string(source), fbb.create_string(note));
    let args = fb::SetFeedbackArgs { source: Some(source), id, state: fb::FeedbackState(state), note: Some(note) };
    let set = fb::SetFeedback::create(&mut fbb, &args);
    fbb.finish(set, Some(crate::report::SET_FEEDBACK_IDENTIFIER));
    fbb.finished_data().to_vec()
}

async fn post(app: &Arc<App>, origin: Option<&str>, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder().method(Method::POST).uri("/api/feedback").header(header::HOST, HOST);
    if let Some(origin) = origin {
        request = request.header(header::ORIGIN, origin);
    }
    let response = router(app.clone()).oneshot(request.body(Body::from(body)).unwrap()).await.unwrap();
    (response.status(), response.into_body().collect().await.unwrap().to_bytes().to_vec())
}

fn own() -> Option<&'static str> {
    Some("http://ops-host.example.test:9993")
}

#[tokio::test]
async fn feedback_is_a_flatbuffers_list_that_is_never_cached() {
    // Arrange
    let dir = web_dir();
    let app = app(dir.path());
    with_feedback(&app);
    // Act
    let (status, kind, cache, body) = send(app, Method::GET, "/api/feedback").await;
    // Assert
    assert_eq!((status, kind.as_str(), cache.as_str()), (StatusCode::OK, REPORT_TYPE, "no-store"));
    let list = flatbuffers::root::<fb::FeedbackList>(&body).unwrap();
    assert_eq!(list.items().unwrap().get(0).text(), Some("卡住了"));
}

#[tokio::test]
async fn a_change_is_stored_answered_and_told_to_the_live_pages() {
    // Arrange
    let dir = web_dir();
    let app = app(dir.path());
    with_feedback(&app);
    let before = *app.version.borrow();
    // Act
    let (status, body) = post(&app, own(), change("game", 7, 2, " 3.0.3 修了 ")).await;
    // Assert
    assert_eq!(status, StatusCode::OK);
    let item = flatbuffers::root::<fb::FeedbackList>(&body).unwrap().items().unwrap().get(0);
    assert_eq!((item.state(), item.note()), (fb::FeedbackState::Fixed, Some("3.0.3 修了")));
    assert!(*app.version.borrow() > before);
    let report = app.report(2).unwrap();
    assert_eq!(fb::root_as_report(&report).unwrap().feedback().unwrap().new_count(), 0);
}

#[tokio::test]
async fn a_change_without_an_origin_or_from_another_one_is_refused() {
    // Arrange
    let dir = web_dir();
    let app = app(dir.path());
    with_feedback(&app);
    let mut answers = Vec::new();
    // Act
    for origin in [None, Some("null"), Some("https://evil.example.test"), Some("http://ops-host.example.test:9994")] {
        answers.push(post(&app, origin, change("game", 7, 2, "")).await.0);
    }
    // Assert
    assert_eq!(answers, [StatusCode::FORBIDDEN; 4]);
    assert!(app.store.lock().unwrap().triage("game").unwrap().is_empty());
}

#[tokio::test]
async fn a_change_that_makes_no_sense_is_refused() {
    // Arrange
    let dir = web_dir();
    let app = app(dir.path());
    with_feedback(&app);
    let mut cut = change("game", 7, 2, "x");
    cut.truncate(20);
    let cases = [
        ("unknown id", change("game", 8, 2, ""), StatusCode::NOT_FOUND),
        ("unknown source", change("forum", 7, 2, ""), StatusCode::NOT_FOUND),
        ("unknown state", change("game", 7, 9, ""), StatusCode::BAD_REQUEST),
        ("long note", change("game", 7, 2, &"长".repeat(feedback::MAX_NOTE_CHARS + 1)), StatusCode::BAD_REQUEST),
        ("huge body", change("game", 7, 2, &"长".repeat(MAX_BODY)), StatusCode::PAYLOAD_TOO_LARGE),
        ("json", br#"{"id":7,"state":2}"#.to_vec(), StatusCode::BAD_REQUEST),
        ("cut", cut, StatusCode::BAD_REQUEST),
        ("empty", vec![], StatusCode::BAD_REQUEST),
    ];
    // Act
    let mut answers = Vec::new();
    for (what, body, want) in cases {
        answers.push((what, post(&app, own(), body).await.0, want));
    }
    // Assert
    for (what, got, want) in answers {
        assert_eq!(got, want, "{what}");
    }
    assert!(app.store.lock().unwrap().triage("game").unwrap().is_empty());
}

#[tokio::test]
async fn the_longest_note_is_accepted() {
    // Arrange
    let dir = web_dir();
    let app = app(dir.path());
    with_feedback(&app);
    // Act
    let (status, _) = post(&app, own(), change("game", 7, 1, &"🐉".repeat(feedback::MAX_NOTE_CHARS))).await;
    // Assert
    assert_eq!(status, StatusCode::OK);
}
