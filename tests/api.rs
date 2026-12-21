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
