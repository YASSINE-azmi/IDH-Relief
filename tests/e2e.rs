//! The whole field workflow through the local API: make a card, photograph
//! its code, scan the photo, unlock, and read the same record and image back.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use idh_relief::operation::Operation;
use idh_relief::server::{AppState, router};
use idh_smc::simulate::{Distortion, photograph};
use serde_json::{Value, json};
use std::io::Cursor;
use tower::ServiceExt;

const TOKEN: &str = "test-token-0123456789";

async fn send(app: &axum::Router, method: &str, path: &str, kind: &str, body: Vec<u8>) -> Value {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "127.0.0.1:7878")
        .header("x-relief-token", TOKEN)
        .header("content-type", kind)
        .body(Body::from(body))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 4 << 20)
        .await
        .unwrap();
    assert_eq!(
        status,
        StatusCode::OK,
        "{method} {path}: {}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).unwrap()
}

async fn post(app: &axum::Router, path: &str, body: Value) -> Value {
    let body = body.to_string().into_bytes();
    send(app, "POST", path, "application/json", body).await
}

fn png(img: &image::DynamicImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn from_png(b64: &Value) -> image::DynamicImage {
    image::load_from_memory(&B64.decode(b64.as_str().unwrap()).unwrap()).unwrap()
}

/// The code's modules, read from the preview (2 px per module, 4-module
/// quiet zone).
fn matrix(preview: &image::GrayImage) -> idh_smc::Matrix {
    let size = preview.width() / 2 - 8;
    let modules = (0..size * size)
        .map(|i| preview.get_pixel((i % size + 4) * 2, (i / size + 4) * 2).0[0] < 128)
        .collect();
    idh_smc::Matrix::from_modules(size as usize, modules).unwrap()
}

#[tokio::test]
async fn issue_print_scan_unlock() {
    let dir = tempfile::tempdir().unwrap();
    let op = Operation::create(dir.path(), "Flood response", "Clinic 3").unwrap();
    let app = router(AppState::new(op, TOKEN.into(), 7878));
    let pass = json!({ "passphrase": "correct horse battery" });
    post(&app, "/api/keys/create", pass.clone()).await;

    let portrait = image::RgbImage::from_fn(64, 64, |x, y| {
        image::Rgb([(x * 3 + 20) as u8, (y * 3 + 10) as u8, (x + y) as u8])
    });
    let made = post(
        &app,
        "/api/cards",
        json!({
            "record": { "Person": {
                "name": "Amina Haddad — أمينة",
                "age": 34,
                "allergies": "penicillin",
                "triage": { "category": "Delayed", "at_min": 10, "note": "left arm" },
            }},
            "tier": "Standard",
            "image_b64": B64.encode(png(&portrait.clone().into())),
        }),
    )
    .await;
    assert_eq!(made["image_side"], 64);

    let photo = photograph(
        &matrix(&from_png(&made["preview_png_b64"]).to_luma8()),
        &Distortion {
            tilt_deg: 25.0,
            blur_sigma: 1.0,
            jpeg_quality: Some(80),
            ..Distortion::default()
        },
        7,
    );
    let photo = image::GrayImage::from_raw(photo.width, photo.height, photo.gray).unwrap();
    let mut form = b"--edge\r\nContent-Disposition: form-data; name=\"photos\"; filename=\"IMG_0042.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
    form.extend(png(&photo.into()));
    form.extend(b"\r\n--edge--\r\n");
    post(&app, "/api/keys/lock", json!({})).await;
    let kind = "multipart/form-data; boundary=edge";
    let scanned = send(&app, "POST", "/api/scan/photos", kind, form).await;
    assert_eq!(scanned["found"].as_array().unwrap().len(), 1, "{scanned}");

    post(&app, "/api/keys/unlock", pass).await;
    let list = send(&app, "GET", "/api/cards", "application/json", Vec::new()).await;
    let card = &list["cards"][0];
    assert_eq!(card["short_id"], made["short_id"]);
    assert_eq!(card["sightings"][0]["source"]["Photo"], "IMG_0042.png");
    let person = &card["record"]["Person"];
    assert_eq!(person["name"], "Amina Haddad — أمينة");
    assert_eq!(person["age"], 34);
    assert_eq!(person["allergies"], "penicillin");
    assert_eq!(person["triage"]["category"], "Delayed");
    assert_eq!(person["triage"]["note"], "left arm");
    assert_eq!(person["issuer"], "Clinic 3");
    assert_eq!(from_png(&card["image_png_b64"]).to_rgb8(), portrait);
}
