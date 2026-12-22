use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use idh_relief::lab::{DistortionJson, LabInput, LabParams, RgbJson, SweepParam, run, sweep};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

fn params(version: Option<u8>, distortion: DistortionJson) -> LabParams {
    LabParams {
        input: LabInput::Bytes {
            bytes_b64: B64.encode(b"Water point B-12"),
        },
        version,
        ecc: "Q".into(),
        distortion,
        seed: 1,
    }
}

fn occluded(occlusion: f32) -> DistortionJson {
    DistortionJson {
        occlusion,
        ..DistortionJson::default()
    }
}

#[test]
fn clean_run_is_bit_exact() {
    let r = run(&params(Some(10), DistortionJson::default())).unwrap();
    assert!(r.bit_exact);
    assert_eq!(r.output_sha256.as_deref(), Some(r.input_sha256.as_str()));
    assert_eq!((r.version, r.ecc.as_str()), (10, "Q"));
}

#[test]
fn clean_image_run_is_bit_exact() {
    let data: Vec<u8> = (0..16 * 16 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let mut p = params(None, DistortionJson::default());
    p.input = LabInput::Rgb {
        rgb: RgbJson {
            w: 16,
            h: 16,
            data_b64: B64.encode(&data),
        },
    };
    assert!(run(&p).unwrap().bit_exact);
}

#[test]
fn heavy_damage_is_never_a_false_bit_exact() {
    let r = run(&params(Some(10), occluded(0.6))).unwrap();
    assert!(!r.bit_exact);
    assert_ne!(r.output_sha256.as_deref(), Some(r.input_sha256.as_str()));
}

#[test]
fn bad_parameters_are_refused() {
    let clean = DistortionJson::default();
    let mut unknown_level = params(None, clean);
    unknown_level.ecc = "Z".into();
    let zero_scale = DistortionJson {
        px_per_module: 0.0,
        ..clean
    };
    let huge_photo = DistortionJson {
        px_per_module: 20.0,
        ..clean
    };
    for p in [
        unknown_level,
        params(Some(81), clean),
        params(None, zero_scale),
        params(Some(80), huge_photo),
    ] {
        assert!(run(&p).is_err(), "{p:?}");
    }
}

/// Counts the sweep's finished points while running it to the end.
fn full_sweep(
    param: SweepParam,
    range: (f64, f64),
    steps: u32,
    trials: u32,
) -> Vec<(f64, u32, u32)> {
    let calls = AtomicU32::new(0);
    let r = sweep(
        &params(None, DistortionJson::default()),
        param,
        range,
        steps,
        trials,
        &|_| {
            calls.fetch_add(1, Ordering::Relaxed);
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(!r.cancelled);
    assert_eq!(calls.into_inner() as usize, r.points.len());
    r.points
        .iter()
        .map(|p| (p.x, p.successes, p.trials))
        .collect()
}

#[test]
fn sweep_is_capped_at_500() {
    let points = full_sweep(SweepParam::Occlusion, (0.0, 0.0), 20, 10_000);
    assert_eq!(points.len(), 20);
    assert_eq!(points.iter().map(|p| p.2).sum::<u32>(), 500);
}

#[test]
fn sweep_shows_damage_and_covers_the_range() {
    let points = full_sweep(SweepParam::Occlusion, (0.0, 0.9), 2, 4);
    assert_eq!(points, [(0.0, 4, 4), (0.9, 0, 4)]);
    let points = full_sweep(SweepParam::JpegQuality, (80.0, 95.0), 3, 1);
    assert_eq!(
        points.iter().map(|p| p.0).collect::<Vec<_>>(),
        [80.0, 88.0, 95.0]
    );
}

#[test]
fn sweep_out_of_range_is_refused_before_it_starts() {
    let p = params(None, DistortionJson::default());
    for range in [(0.0, 90.0), (f64::NAN, 1.0)] {
        let r = sweep(
            &p,
            SweepParam::TiltDeg,
            range,
            5,
            1,
            &|_| panic!("ran a trial"),
            &AtomicBool::new(false),
        );
        assert!(r.is_err(), "{range:?}");
    }
}

#[test]
fn cancel_stops_a_sweep() {
    let cancel = AtomicBool::new(false);
    let r = sweep(
        &params(None, DistortionJson::default()),
        SweepParam::BlurSigma,
        (0.0, 1.0),
        10,
        5,
        &|_| cancel.store(true, Ordering::Relaxed),
        &cancel,
    )
    .unwrap();
    assert!(r.cancelled);
    assert_eq!(r.points.len(), 1, "only the point that finished");
}

/// The fixture is a report of the in-browser backend for the same
/// parameters, with the photo's pixels left out.
#[test]
fn report_json_matches_shared_shape() {
    let expected: Value = serde_json::from_str(include_str!("data/lab_report_wasm.json")).unwrap();
    let mut p = params(Some(5), DistortionJson::default());
    p.input = LabInput::Bytes {
        bytes_b64: B64.encode(b"hello"),
    };
    p.ecc = "M".into();
    let mut got = serde_json::to_value(run(&p).unwrap()).unwrap();
    for stage in ["encode", "simulate", "decode"] {
        assert!(got["timings_ms"][stage].is_f64(), "{stage}");
        got["timings_ms"][stage] = expected["timings_ms"][stage].clone();
    }
    assert!(got["photo"]["gray_b64"].is_string());
    got["photo"]["gray_b64"] = expected["photo"]["gray_b64"].clone();
    assert_eq!(got, expected);
}
