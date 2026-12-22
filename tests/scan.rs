use axum::body::Body;
use axum::http::{Request, StatusCode};
use idh_relief::card::{Group, PersonRecord, Record, Tier, build_card};
use idh_relief::crypto;
use idh_relief::operation::Operation;
use idh_relief::scan::{decode_photo_bytes, scan_files, scan_photos};
use idh_relief::server::{AppState, router};
use idh_smc::simulate::{Distortion, photograph};
use tower::ServiceExt;

const HOST: &str = "127.0.0.1:7878";
const TOKEN: &str = "scan-test-token";

fn record(note_len: usize) -> Record {
    Record::Person(PersonRecord {
        card_id: 99,
        name: "Test Person".into(),
        group: Group::Adult,
        note: "n".repeat(note_len),
        ..PersonRecord::default()
    })
}

/// A simulated photo of a card, as PNG bytes.
fn card_photo(tier: Tier, note_len: usize, canvas: (u32, u32), fraction: f32) -> (u8, Vec<u8>) {
    let (pk, _) = crypto::generate();
    let card = build_card(record(note_len), None, tier, &pk).unwrap().card;
    let d = Distortion {
        tilt_deg: 15.0,
        canvas: Some(canvas),
        code_fraction: Some(fraction),
        ..Distortion::default()
    };
    let photo = photograph(&card.matrix, &d, 7);
    let img = image::GrayImage::from_raw(photo.width, photo.height, photo.gray).unwrap();
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    (card.version, png)
}

#[test]
fn standard_card_at_webcam_resolution_decodes() {
    let (version, png) = card_photo(Tier::Standard, 4100, (1920, 1080), 0.5);
    assert!((48..=56).contains(&version), "version {version}");
    let found = decode_photo_bytes(&png).unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].is_ok());
}

#[test]
fn full_card_at_phone_resolution_decodes() {
    let (version, png) = card_photo(Tier::Full, 7900, (4000, 3000), 0.6);
    assert_eq!(version, 80);
    let found = decode_photo_bytes(&png).unwrap();
    assert!(matches!(found.as_slice(), [Ok(_)]));
}

#[test]
fn many_photos_keep_their_order_and_names() {
    let (_, card) = card_photo(Tier::Standard, 100, (1280, 720), 0.5);
    let photos: Vec<(String, Vec<u8>)> = (0..6)
        .map(|i| match i % 2 {
            0 => (format!("{i}.png"), card.clone()),
            _ => (format!("{i}.txt"), b"not a photo".to_vec()),
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let mut paths: Vec<_> = photos.iter().map(|(n, _)| dir.path().join(n)).collect();
    for (path, (_, bytes)) in paths.iter().zip(&photos) {
        std::fs::write(path, bytes).unwrap();
    }
    paths.push(dir.path().join("missing.png"));
    for (summary, failed) in [
        (scan_photos(&photos), vec!["1.txt", "3.txt", "5.txt"]),
        (
            scan_files(&paths),
            vec!["1.txt", "3.txt", "5.txt", "missing.png"],
        ),
    ] {
        assert_eq!(summary.photos, 3 + failed.len());
        assert_eq!(summary.found_from, ["0.png", "2.png", "4.png"]);
        assert_eq!(summary.found.len(), 3);
        let names: Vec<_> = summary.failures.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, failed);
    }
}

fn app() -> (tempfile::TempDir, axum::Router) {
    let dir = tempfile::tempdir().unwrap();
    let op = Operation::create(dir.path(), "T", "I").unwrap();
    (dir, router(AppState::new(op, TOKEN.into(), 7878)))
}

async fn post(
    app: &axum::Router,
    path: &str,
    content_type: &str,
    body: Vec<u8>,
) -> (StatusCode, String) {
    let req = Request::post(path)
        .header("host", HOST)
        .header("x-relief-token", TOKEN)
        .header("content-type", content_type)
        .body(Body::from(body))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap_or_default();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

fn multipart(files: &[(&str, &[u8])]) -> (String, Vec<u8>) {
    let boundary = "relief-test-boundary";
    let mut body = Vec::new();
    for (name, bytes) in files {
        body.extend(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"photos\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend(b"\r\n");
    }
    body.extend(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[tokio::test]
async fn frame_endpoint_returns_card() {
    let (_d, app) = app();
    let (_, png) = card_photo(Tier::Standard, 100, (1280, 720), 0.5);
    let (s, body) = post(&app, "/api/scan/frame", "image/png", png).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["found"].as_array().unwrap().len(), 1);
    assert_eq!(v["found"][0]["kind"], "Person");
}

#[tokio::test]
async fn foreign_code_is_reported_not_a_card() {
    let code = idh_smc::Encoder::new()
        .encode_bytes(b"https://example.org")
        .unwrap();
    let pic = code.render(&idh_smc::RenderOptions::default());
    let img = image::GrayImage::from_raw(pic.width, pic.height, pic.data).unwrap();
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let found = decode_photo_bytes(&png).unwrap();
    assert!(matches!(found.as_slice(), [Err(why)] if why == "not an IDH Relief card"));
}

#[tokio::test]
async fn photos_endpoint_summarizes_failures() {
    let (_d, app) = app();
    let (_, card) = card_photo(Tier::Standard, 100, (1280, 720), 0.5);
    let blank = {
        let mut png = Vec::new();
        image::GrayImage::from_pixel(400, 300, image::Luma([200]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png
    };
    let (ct, body) = multipart(&[
        ("card.png", &card),
        ("blank.png", &blank),
        ("notes.txt", b"hello"),
    ]);
    let (s, resp) = post(&app, "/api/scan/photos", &ct, body).await;
    assert_eq!(s, StatusCode::OK, "{resp}");
    let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
    assert_eq!(v["photos"], 3);
    assert_eq!(v["found"].as_array().unwrap().len(), 1);
    let failures = v["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 2);
    assert!(
        failures
            .iter()
            .any(|f| f["photo"] == "blank.png" && f["reason"] == "no code found")
    );
    assert!(failures.iter().any(|f| f["photo"] == "notes.txt"));
}

#[tokio::test]
async fn large_photo_upload_is_accepted() {
    // A noisy 6000 × 4000 JPEG (24 MP) at high quality: about 20 MB.
    let mut seed = 5u32;
    let img = image::RgbImage::from_fn(6000, 4000, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let b = seed.to_le_bytes();
        image::Rgb([b[1], b[2], b[3]])
    });
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
        .encode_image(&img)
        .unwrap();
    assert!(jpeg.len() > 15_000_000, "{} bytes", jpeg.len());
    let (_d, app) = app();
    let (ct, body) = multipart(&[("big.jpg", &jpeg)]);
    let (s, resp) = post(&app, "/api/scan/photos", &ct, body).await;
    assert_eq!(s, StatusCode::OK, "{resp}");
}

#[tokio::test]
async fn oversized_upload_is_rejected() {
    let (_d, app) = app();
    let big = vec![0u8; 65 << 20];
    let (ct, body) = multipart(&[("huge.jpg", &big)]);
    let (s, _) = post(&app, "/api/scan/photos", &ct, body).await;
    assert_eq!(s, StatusCode::PAYLOAD_TOO_LARGE);
}
