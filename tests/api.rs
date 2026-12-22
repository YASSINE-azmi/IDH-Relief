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

async fn app_with_keys() -> (tempfile::TempDir, axum::Router) {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let (s, _) = send(
        &app,
        "POST",
        "/api/keys/create",
        r#"{"passphrase":"password1"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    (dir, app)
}

const PERSON: &str = r#"{"tier":"Standard","record":{"Person":{"name":"Amina Haddad","group":"Adult","note":"near the blue mosque"}}}"#;

#[tokio::test]
async fn issued_index_has_no_personal_data() {
    let (dir, app) = app_with_keys().await;
    let (s, body) = send(&app, "POST", "/api/cards", PERSON).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert!(
        body.contains(r#""short_id":"P-"#) && body.contains("preview_png_b64"),
        "{body}"
    );
    let index = std::fs::read_to_string(dir.path().join("issued/index.json")).unwrap();
    assert!(index.contains("\"P-"));
    for secret in ["Amina", "Haddad", "mosque"] {
        assert!(!index.contains(secret));
    }
}

#[tokio::test]
async fn cards_need_a_public_key() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let (s, _) = send(&app, "POST", "/api/cards", PERSON).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn pdf_download_requires_token() {
    let (_dir, app) = app_with_keys().await;
    let (_, body) = send(&app, "POST", "/api/cards", PERSON).await;
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let path = format!("/api/cards/{}.pdf", v["short_id"].as_str().unwrap());
    let no_token = app
        .clone()
        .oneshot(
            Request::get(&path)
                .header("host", HOST_OK)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(no_token.status(), StatusCode::UNAUTHORIZED);
    let with = app
        .clone()
        .oneshot(
            Request::get(&path)
                .header("host", HOST_OK)
                .header("x-relief-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(with.status(), StatusCode::OK);
    assert_eq!(with.headers()["content-type"], "application/pdf");
    let (s, _) = send(&app, "GET", "/api/cards/P-0000-0000-00000.pdf", "").await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn large_image_upload_is_accepted() {
    use base64::Engine;
    // A noisy 1600 × 1600 PNG: about 7.5 MB, 10 MB as base64.
    let mut seed = 1u32;
    let img = image::RgbImage::from_fn(1600, 1600, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let b = seed.to_le_bytes();
        image::Rgb([b[1], b[2], b[3]])
    });
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    assert!(b64.len() > 10_000_000);
    let (_dir, app) = app_with_keys().await;
    let body = format!(
        r#"{{"tier":"Full","image_kind":"Portrait","image_b64":"{b64}","record":{{"Person":{{"name":"X"}}}}}}"#
    );
    let (s, resp) = send(&app, "POST", "/api/cards", &body).await;
    assert_eq!(s, StatusCode::OK, "{}", &resp[..resp.len().min(200)]);
}

#[tokio::test]
async fn cards_api_locked_without_unlock() {
    let (_dir, app) = app_with_keys().await;
    let (s, body) = send(&app, "GET", "/api/cards", "").await;
    assert_eq!(
        (s, body.as_str()),
        (StatusCode::LOCKED, r#"{"error":"locked"}"#)
    );
}

#[tokio::test]
async fn scanned_card_appears_in_the_list_after_unlock() {
    use base64::Engine;
    let (dir, app) = app_with_keys().await;
    let (_, made) = send(&app, "POST", "/api/cards", PERSON).await;
    let made: serde_json::Value = serde_json::from_str(&made).unwrap();
    let png = base64::engine::general_purpose::STANDARD
        .decode(made["preview_png_b64"].as_str().unwrap())
        .unwrap();
    // Scanned while locked: stored sealed, no details returned.
    let req = Request::post("/api/scan/frame")
        .header("host", HOST_OK)
        .header("x-relief-token", TOKEN)
        .header("content-type", "image/png")
        .body(Body::from(png.clone()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let body = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    let scanned: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(scanned["found"][0].get("short_id").is_none());
    for f in std::fs::read_dir(dir.path().join("cards")).unwrap() {
        let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
        assert!(!text.contains("Amina"));
    }

    send(
        &app,
        "POST",
        "/api/keys/unlock",
        r#"{"passphrase":"password1"}"#,
    )
    .await;
    let (s, list) = send(&app, "GET", "/api/cards", "").await;
    assert_eq!(s, StatusCode::OK);
    let list: serde_json::Value = serde_json::from_str(&list).unwrap();
    assert_eq!(list["cards"].as_array().unwrap().len(), 1);
    assert_eq!(list["cards"][0]["short_id"], made["short_id"]);
    assert_eq!(list["cards"][0]["record"]["Person"]["name"], "Amina Haddad");

    let (s, _) = send(&app, "POST", "/api/cards/clear", "").await;
    assert_eq!(s, StatusCode::OK);
    let (_, list) = send(&app, "GET", "/api/cards", "").await;
    assert!(list.contains(r#""cards":[]"#), "{list}");
}

/// Everything entered on a household card and a triaged person card comes
/// back in the list, with links to other cards as short ids.
#[tokio::test]
async fn list_returns_every_field() {
    use base64::Engine;
    let (_dir, app) = app_with_keys().await;
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(64, 64, image::Rgb([200, 80, 40]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let image_b64 = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
    let household =
        r#"{"image_b64":"IMAGE","record":{"Household":{"location_hint":"Block C","gps":[33.5,-7.6],
        "members":[{"name":"Omar","age":8,"group":"Child","person_id":0}],"injured":[1,2,3],
        "trapped":4,"needs":40,"contact_phone":"555-0100","note":"2nd floor"}},"tier":"Standard"}"#
            .replace("IMAGE", &image_b64);
    let person = r#"{"record":{"Person":{"name":"Amina","household_id":0,
        "triage":{"category":"Delayed","at_min":0,"note":"arm"}}},"tier":"Standard"}"#;
    json(
        &app,
        "POST",
        "/api/keys/unlock",
        r#"{"passphrase":"password1"}"#,
    )
    .await;
    for card in [household.as_str(), person] {
        let made = json(&app, "POST", "/api/cards", card).await;
        let png = base64::engine::general_purpose::STANDARD
            .decode(made["preview_png_b64"].as_str().unwrap())
            .unwrap();
        let req = Request::post("/api/scan/frame")
            .header("host", HOST_OK)
            .header("x-relief-token", TOKEN)
            .body(Body::from(png))
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
    let list = json(&app, "GET", "/api/cards", "").await;
    let record = |kind: &str| {
        let cards = list["cards"].as_array().unwrap();
        let card = cards.iter().find(|c| c["kind"] == kind).unwrap();
        card["record"][kind].clone()
    };
    let h = record("Household");
    assert_eq!(h["needs"], 40);
    assert!(h.get("image").is_none(), "the image travels as a PNG");
    let cards = list["cards"].as_array().unwrap();
    assert!(cards.iter().any(|c| c["image_png_b64"].is_string()));
    assert_eq!(h["injured"], serde_json::json!([1, 2, 3]));
    assert_eq!(h["members"][0]["person_id"], "P-0000-0000-00000");
    let p = record("Person");
    assert_eq!(p["household_id"], "H-0000-0000-00000");
    assert_eq!(
        p["triage"]["at_min"], p["issued_min"],
        "stamped when issued"
    );
}

const LAB_PARAMS: &str =
    r#"{"input":{"bytes_b64":"aGVsbG8="},"version":1,"ecc":"M","distortion":{},"seed":0}"#;

async fn json(app: &axum::Router, method: &str, path: &str, body: &str) -> serde_json::Value {
    let (s, body) = send(app, method, path, body).await;
    assert_eq!(s, StatusCode::OK, "{method} {path}: {body}");
    serde_json::from_str(&body).unwrap()
}

#[tokio::test]
async fn lab_encodes_and_runs() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let r = json(&app, "POST", "/api/lab/run", LAB_PARAMS).await;
    assert_eq!(r["bit_exact"], true);
    let r = json(&app, "POST", "/api/lab/encode", LAB_PARAMS).await;
    assert_eq!(r["version"], 1);
    let side = (r["modules"].as_u64().unwrap() + 8) * 4;
    assert_eq!(r["image"]["width"], side);
    let bad = LAB_PARAMS.replace("\"M\"", "\"Z\"");
    let (s, _) = send(&app, "POST", "/api/lab/run", &bad).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Over the default 2 MB limit but under the lab's: read, then refused as too large for a code.
    let big = LAB_PARAMS.replace("aGVsbG8=", &"AAAA".repeat(1 << 20));
    let (s, _) = send(&app, "POST", "/api/lab/run", &big).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn lab_sweep_job_finishes_and_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let body = format!(
        r#"{{"params":{LAB_PARAMS},"param":"tilt_deg","range":[0,10],"steps":2,"trials":3}}"#
    );
    let id = json(&app, "POST", "/api/lab/sweep", &body).await["id"].clone();
    let path = format!("/api/lab/sweep/{id}");
    let r = loop {
        let r = json(&app, "GET", &path, "").await;
        if r["done"] == true {
            break r;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    assert_eq!(r["points"].as_array().unwrap().len(), 2);
    assert_eq!(
        (&r["total"], &r["points"][0]["trials"]),
        (&2.into(), &3.into())
    );
    json(&app, "DELETE", &path, "").await;
    let (s, _) = send(&app, "GET", &path, "").await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn lab_sweep_reports_a_bad_range_and_can_be_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let sweep = |to: u32, trials: u32| {
        format!(
            r#"{{"params":{LAB_PARAMS},"param":"tilt_deg","range":[0,{to}],"steps":20,"trials":{trials}}}"#
        )
    };
    let id = json(&app, "POST", "/api/lab/sweep", &sweep(90, 1)).await["id"].clone();
    let path = format!("/api/lab/sweep/{id}");
    let (s, body) = loop {
        let (s, body) = send(&app, "GET", &path, "").await;
        if s != StatusCode::OK {
            break (s, body);
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(body.contains("tilt_deg"), "{body}");

    let id = json(&app, "POST", "/api/lab/sweep", &sweep(60, 25)).await["id"].clone();
    let r = json(&app, "DELETE", &format!("/api/lab/sweep/{id}"), "").await;
    assert_eq!(r["cancelled"], true);
    assert!(r["points"].as_array().unwrap().len() < 20);
}

/// A double click must not write two keypairs over each other: cards sealed
/// to the lost one could never be read.
#[tokio::test]
async fn keys_created_twice_at_once_are_created_once() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let create = |pass: &str| {
        let req = Request::post("/api/keys/create")
            .header("host", HOST_OK)
            .header("x-relief-token", TOKEN)
            .header("content-type", "application/json")
            .body(Body::from(format!(r#"{{"passphrase":"{pass}"}}"#)))
            .unwrap();
        app.clone().oneshot(req)
    };
    let (a, b) = tokio::join!(create("password-a"), create("password-b"));
    let (a, b) = (a.unwrap().status(), b.unwrap().status());
    let winner = match (a, b) {
        (StatusCode::OK, StatusCode::BAD_REQUEST) => "password-a",
        (StatusCode::BAD_REQUEST, StatusCode::OK) => "password-b",
        other => panic!("exactly one must succeed: {other:?}"),
    };
    let body = format!(r#"{{"passphrase":"{winner}"}}"#);
    let status = json(&app, "POST", "/api/keys/unlock", &body).await;
    assert_eq!(status["unlocked"], true);
}

/// `keygen` in another terminal while the server runs: the server must see
/// the new keys, and saving the settings must not erase them.
#[tokio::test]
async fn keys_made_by_another_process_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(state(dir.path()));
    let mut other = Operation::open(dir.path()).unwrap();
    let pk = idh_relief::keys::create_keys(&mut other, "password1").unwrap();
    let body = r#"{"name":"Renamed","issuer":"Clinic 9"}"#;
    let status = json(&app, "POST", "/api/operation", body).await;
    assert_eq!(status["public_key"], pk.to_b64());
    let unlock = r#"{"passphrase":"password1"}"#;
    let status = json(&app, "POST", "/api/keys/unlock", unlock).await;
    assert_eq!(status["unlocked"], true);
}

/// Settings that lost the public key get it back from the private key.
#[tokio::test]
async fn unlock_restores_a_lost_public_key() {
    let (dir, app) = app_with_keys().await;
    let mut op = Operation::open(dir.path()).unwrap();
    let pk = op.settings.public_key_b64.take();
    op.save().unwrap();
    let unlock = r#"{"passphrase":"password1"}"#;
    json(&app, "POST", "/api/keys/unlock", unlock).await;
    let op = Operation::open(dir.path()).unwrap();
    assert_eq!(op.settings.public_key_b64, pk);
}
