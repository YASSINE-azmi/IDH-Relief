use axum::body::Body;
use axum::http::{Request, Response, StatusCode};
use idh_relief::operation::Operation;
use idh_relief::server::{AppState, router};
use tower::ServiceExt;

const PORT: u16 = 7878;
const HOST_OK: &str = "127.0.0.1:7878";
const TOKEN: &str = "test-token-0123456789";

fn state(dir: &std::path::Path) -> AppState {
    let op = Operation::create(dir, "Test operation", "Shelter 7").unwrap();
    AppState::new(op, TOKEN.into(), PORT)
}

async fn call(path: &str, host: &str, token: Option<&str>) -> Response<Body> {
    let dir = tempfile::tempdir().unwrap();
    let mut req = Request::get(path).header("host", host);
    if let Some(t) = token {
        req = req.header("x-relief-token", t);
    }
    router(state(dir.path()))
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[test]
fn create_then_open_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let made = Operation::create(dir.path(), "Flood response", "Clinic 3").unwrap();
    assert!(dir.path().join("cards").is_dir() && dir.path().join("issued").is_dir());
    let opened = Operation::open(dir.path()).unwrap();
    assert_eq!(opened.settings, made.settings);
    assert_eq!(opened.settings.issuer, "Clinic 3");
    assert!(
        Operation::create(dir.path(), "again", "x").is_err(),
        "never overwrites"
    );
}

#[test]
fn open_missing_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        Operation::open(dir.path()),
        Err(idh_relief::Error::NotFound(_))
    ));
}

#[tokio::test]
async fn health_needs_token() {
    assert_eq!(
        call("/api/health", HOST_OK, None).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call("/api/health", HOST_OK, Some("wrong")).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn health_with_token() {
    assert_eq!(
        call("/api/health", HOST_OK, Some(TOKEN)).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        call("/api/health", "localhost:7878", Some(TOKEN))
            .await
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn foreign_host_rejected() {
    for host in ["evil.example:7878", "127.0.0.1:9999", "127.0.0.1"] {
        assert_eq!(
            call("/api/health", host, Some(TOKEN)).await.status(),
            StatusCode::FORBIDDEN,
            "{host}"
        );
    }
    assert_eq!(
        call("/", "evil.example:7878", None).await.status(),
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn refusals_carry_security_headers() {
    for r in [
        call("/api/health", HOST_OK, None).await,
        call("/", "evil.example:7878", None).await,
    ] {
        assert_eq!(r.headers()["x-content-type-options"], "nosniff");
        assert!(r.headers().contains_key("content-security-policy"));
    }
}

#[tokio::test]
async fn no_cors_headers() {
    let r = call("/api/health", HOST_OK, Some(TOKEN)).await;
    assert!(r.headers().get("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn serves_index_and_assets() {
    for (path, kind) in [
        ("/", "text/html"),
        ("/app.js", "text/javascript"),
        ("/style.css", "text/css"),
    ] {
        let r = call(path, HOST_OK, None).await;
        assert_eq!(r.status(), StatusCode::OK, "{path}");
        assert!(
            r.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with(kind),
            "{path}"
        );
    }
    assert_eq!(
        call("/missing.js", HOST_OK, None).await.status(),
        StatusCode::NOT_FOUND
    );
}

async fn send(app: &axum::Router, method: &str, path: &str, body: &str) -> (StatusCode, String) {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("host", HOST_OK)
        .header("x-relief-token", TOKEN)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn unlock_rejects_wrong_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let (s, _) = send(&app, "POST", "/api/keys/unlock", r#"{"passphrase":"x"}"#).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "no keys yet");
    let (s, body) = send(
        &app,
        "POST",
        "/api/keys/create",
        r#"{"passphrase":"correct horse"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let (s, body) = send(
        &app,
        "POST",
        "/api/keys/unlock",
        r#"{"passphrase":"wrong"}"#,
    )
    .await;
    assert_eq!(
        (s, body.as_str()),
        (StatusCode::UNAUTHORIZED, r#"{"error":"bad passphrase"}"#)
    );
}

#[tokio::test]
async fn keys_create_unlock_lock_flow() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let (_, body) = send(&app, "GET", "/api/operation", "").await;
    assert!(
        body.contains(r#""has_private_key":false"#) && body.contains(r#""unlocked":false"#),
        "{body}"
    );
    send(
        &app,
        "POST",
        "/api/keys/create",
        r#"{"passphrase":"password1"}"#,
    )
    .await;
    let (s, body) = send(
        &app,
        "POST",
        "/api/keys/unlock",
        r#"{"passphrase":"password1"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains(r#""unlocked":true"#), "{body}");
    let (_, body) = send(&app, "POST", "/api/keys/lock", "").await;
    assert!(body.contains(r#""unlocked":false"#), "{body}");
    let (s, text) = send(&app, "GET", "/api/keys/public", "").await;
    assert_eq!(s, StatusCode::OK);
    assert!(text.starts_with("IDH Relief public key\n"));
    let (s, body) = send(
        &app,
        "POST",
        "/api/operation",
        r#"{"name":"Flood 26","issuer":"Shelter 9"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("Shelter 9"));
}

#[tokio::test]
async fn import_public_key_text() {
    let issuer_dir = tempfile::tempdir().unwrap();
    let mut issuer = Operation::create(issuer_dir.path(), "A", "B").unwrap();
    let pk = idh_relief::keys::create_keys(&mut issuer, "password1").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let text = idh_relief::keys::public_file_text(&pk);
    let (s, body) = send(&app, "POST", "/api/keys/import", &text).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert!(body.contains(&pk.to_b64()));
    let (s, _) = send(&app, "POST", "/api/keys/import", "not a key").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}
