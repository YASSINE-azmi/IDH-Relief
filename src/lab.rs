//! The robustness lab: encode something, photograph the code with simulated
//! damage, decode the photo and compare the result bit for bit.
//!
//! The JSON shapes match the `idh-smc` browser demo, so both run the same
//! lab screen. Nothing here is encrypted or stored: the lab is for test
//! data, not for cards.
//!
//! # Examples
//!
//! ```
//! let params: idh_relief::lab::LabParams = serde_json::from_str(
//!     r#"{ "input": { "bytes_b64": "aGVsbG8=" }, "version": null, "ecc": "Q",
//!          "distortion": { "tilt_deg": 20, "occlusion": 0.02 }, "seed": 1 }"#,
//! )
//! .unwrap();
//! assert!(idh_relief::lab::run(&params)?.bit_exact);
//! # Ok::<(), idh_relief::Error>(())
//! ```

use crate::crypto::sha256_hex;
use crate::{Error, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use idh_smc::image::{Channels, ImageView, decompress};
use idh_smc::simulate::{Distortion, SimPhoto, photograph};
use idh_smc::{
    Decoded, EccLevel, Encoder, LumaView, Matrix, PayloadKind, RenderOptions, Version, decode_photo,
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Most trials in one sweep, over all its points.
pub const MAX_SWEEP_TRIALS: u32 = 500;
/// Most points in one sweep.
pub const MAX_SWEEP_STEPS: u32 = 20;
/// Largest simulated photo side, in pixels, the lab accepts.
const MAX_PHOTO_SIDE: f64 = 4000.0;
/// Largest photo in a report, so the lab screen stays light.
const PREVIEW_MAX: (u32, u32) = (1600, 1200);

/// What the lab encodes: raw bytes, or an RGB image stored losslessly.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum LabInput {
    /// Arbitrary bytes.
    Bytes {
        /// The bytes, base64-encoded.
        bytes_b64: String,
    },
    /// An 8-bit RGB image.
    Rgb {
        /// The image.
        rgb: RgbJson,
    },
}

/// An 8-bit RGB image.
#[derive(Debug, Clone, Deserialize)]
pub struct RgbJson {
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// `w × h × 3` bytes, row by row, base64-encoded.
    pub data_b64: String,
}

/// The damage applied to a simulated photo. Fields left out of the JSON take
/// the defaults of a clean, straight shot at 6 pixels per module.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DistortionJson {
    /// Camera tilt in degrees, 0–80.
    pub tilt_deg: f32,
    /// Rotation in the image plane in degrees, ±360.
    pub rotate_deg: f32,
    /// Pixels per module before perspective, 1–20.
    pub px_per_module: f32,
    /// Gaussian blur standard deviation in pixels, 0–10.
    pub blur_sigma: f32,
    /// Gaussian noise standard deviation in gray levels, 0–100.
    pub noise_sigma: f32,
    /// Fraction of pixels replaced by black or white, 0–1.
    pub salt_pepper: f32,
    /// Light fall-off across the photo, 0–1.
    pub gradient: f32,
    /// Fraction of the code covered, 0–1.
    pub occlusion: f32,
    /// JPEG-like quantization quality, 1–100, or `None` for none.
    pub jpeg_quality: Option<u8>,
    /// Radial lens distortion, ±0.5.
    pub radial_k1: f32,
}

impl Default for DistortionJson {
    fn default() -> Self {
        let d = Distortion::default();
        Self {
            tilt_deg: d.tilt_deg,
            rotate_deg: d.rotate_deg,
            px_per_module: d.px_per_module,
            blur_sigma: d.blur_sigma,
            noise_sigma: d.noise_sigma,
            salt_pepper: d.salt_pepper,
            gradient: d.gradient,
            occlusion: d.occlusion,
            jpeg_quality: d.jpeg_quality,
            radial_k1: d.radial_k1,
        }
    }
}

impl DistortionJson {
    /// Checks every field against the range the simulator handles, so no
    /// request can make it panic or allocate a huge photo.
    fn to_distortion(self, code_side: usize) -> Result<Distortion> {
        for (name, v, lo, hi) in [
            ("tilt_deg", self.tilt_deg, 0.0, 80.0),
            ("rotate_deg", self.rotate_deg, -360.0, 360.0),
            ("px_per_module", self.px_per_module, 1.0, 20.0),
            ("blur_sigma", self.blur_sigma, 0.0, 10.0),
            ("noise_sigma", self.noise_sigma, 0.0, 100.0),
            ("salt_pepper", self.salt_pepper, 0.0, 1.0),
            ("gradient", self.gradient, 0.0, 1.0),
            ("occlusion", self.occlusion, 0.0, 1.0),
            ("radial_k1", self.radial_k1, -0.5, 0.5),
        ] {
            if !(lo..=hi).contains(&v) {
                return Err(Error::InvalidInput(format!(
                    "{name} must be between {lo} and {hi}"
                )));
            }
        }
        if self.jpeg_quality.is_some_and(|q| !(1..=100).contains(&q)) {
            return Err(Error::InvalidInput(
                "jpeg_quality must be between 1 and 100".into(),
            ));
        }
        // The photo the simulator makes: the code and its 4-module quiet
        // zone, with 60 % margin and 16 px.
        let side = ((code_side as f64 + 8.0) * f64::from(self.px_per_module) * 1.6).ceil() + 16.0;
        if side > MAX_PHOTO_SIDE {
            return Err(Error::InvalidInput(format!(
                "px_per_module is too large for this version (photo side over {MAX_PHOTO_SIDE} px)"
            )));
        }
        Ok(Distortion {
            tilt_deg: self.tilt_deg,
            rotate_deg: self.rotate_deg,
            px_per_module: self.px_per_module,
            blur_sigma: self.blur_sigma,
            noise_sigma: self.noise_sigma,
            salt_pepper: self.salt_pepper,
            gradient: self.gradient,
            occlusion: self.occlusion,
            jpeg_quality: self.jpeg_quality,
            radial_k1: self.radial_k1,
            ..Distortion::default()
        })
    }
}

/// One lab trial: what to encode, how, and the damage to simulate.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabParams {
    /// What to encode.
    pub input: LabInput,
    /// Code version 1–80, or `None` for the smallest that fits.
    pub version: Option<u8>,
    /// Error-correction level: `"L"`, `"M"`, `"Q"` or `"H"`.
    pub ecc: String,
    /// Damage applied to the simulated photo.
    #[serde(default)]
    pub distortion: DistortionJson,
    /// Seed of the simulator's random choices.
    #[serde(default)]
    pub seed: u64,
}

/// Milliseconds spent in each stage of a trial.
#[derive(Debug, Clone, Serialize)]
pub struct Timings {
    /// Encoding.
    pub encode: f64,
    /// Simulating the photo.
    pub simulate: f64,
    /// Decoding the photo.
    pub decode: f64,
}

/// A grayscale picture.
#[derive(Debug, Clone, Serialize)]
pub struct GrayJson {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height` bytes, base64-encoded.
    pub gray_b64: String,
}

/// The result of one trial.
#[derive(Debug, Clone, Serialize)]
pub struct LabReport {
    /// The decoded content is identical to the input.
    pub bit_exact: bool,
    /// SHA-256 of the input bytes, or of the input image's pixels.
    pub input_sha256: String,
    /// SHA-256 of what was decoded, or `None` when nothing was.
    pub output_sha256: Option<String>,
    /// Version of the code.
    pub version: u8,
    /// Error-correction level of the code.
    pub ecc: String,
    /// Symbols the error correction changed.
    pub corrected: usize,
    /// Symbols read as erasures.
    pub erasures: usize,
    /// Time per stage.
    pub timings_ms: Timings,
    /// The simulated photo, downscaled to at most 1600 × 1200.
    pub photo: GrayJson,
}

/// A rendered code, ready to draw.
#[derive(Debug, Clone, Serialize)]
pub struct EncodeReport {
    /// Code version.
    pub version: u8,
    /// Error-correction level.
    pub ecc: String,
    /// Modules per side.
    pub modules: usize,
    /// The code at 4 pixels per module, with a 4-module quiet zone.
    pub image: GrayJson,
}

/// The damage value a sweep varies, named in JSON as its
/// [`DistortionJson`] field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SweepParam {
    /// `tilt_deg`
    TiltDeg,
    /// `occlusion`
    Occlusion,
    /// `blur_sigma`
    BlurSigma,
    /// `noise_sigma`
    NoiseSigma,
    /// `gradient`
    Gradient,
    /// `jpeg_quality`, rounded to whole numbers
    JpegQuality,
    /// `px_per_module`
    PxPerModule,
}

impl SweepParam {
    fn set(self, d: &mut DistortionJson, x: f64) {
        let v = x as f32;
        match self {
            Self::TiltDeg => d.tilt_deg = v,
            Self::Occlusion => d.occlusion = v,
            Self::BlurSigma => d.blur_sigma = v,
            Self::NoiseSigma => d.noise_sigma = v,
            Self::Gradient => d.gradient = v,
            // The cast saturates, so values out of range stay out of range.
            Self::JpegQuality => d.jpeg_quality = Some(x as u8),
            Self::PxPerModule => d.px_per_module = v,
        }
    }
}

/// One point of a sweep.
#[derive(Debug, Clone, Serialize)]
pub struct SweepPoint {
    /// Value of the swept parameter.
    pub x: f64,
    /// Trials that decoded bit-exact.
    pub successes: u32,
    /// Trials run.
    pub trials: u32,
}

/// A robustness sweep.
#[derive(Debug, Clone, Serialize)]
pub struct SweepReport {
    /// One entry per finished value.
    pub points: Vec<SweepPoint>,
    /// The sweep was stopped before its last point.
    pub cancelled: bool,
}

fn parse_ecc(s: &str) -> Result<EccLevel> {
    match s {
        "L" => Ok(EccLevel::Low),
        "M" => Ok(EccLevel::Medium),
        "Q" => Ok(EccLevel::Quartile),
        "H" => Ok(EccLevel::High),
        _ => Err(Error::InvalidInput(format!(
            "unknown error-correction level {s:?}; use L, M, Q or H"
        ))),
    }
}

fn from_b64(s: &str) -> Result<Vec<u8>> {
    B64.decode(s)
        .map_err(|_| Error::InvalidInput("the input is not base64".into()))
}

/// Encodes the input; returns the code and the content it must decode to.
fn encode_input(input: &LabInput, version: Option<u8>, ecc: &str) -> Result<(Matrix, Vec<u8>)> {
    let mut enc = Encoder::new().ecc(parse_ecc(ecc)?);
    if let Some(v) = version {
        enc = enc.version(Version::new(v)?);
    }
    match input {
        LabInput::Bytes { bytes_b64 } => {
            let bytes = from_b64(bytes_b64)?;
            Ok((enc.encode_bytes(&bytes)?, bytes))
        }
        LabInput::Rgb { rgb } => {
            let data = from_b64(&rgb.data_b64)?;
            let matrix = enc.encode_image(&ImageView::rgb8(rgb.w, rgb.h, &data)?)?;
            Ok((matrix, data))
        }
    }
}

/// What a code carries, as the user put it in: bytes as they are, images as
/// RGB pixels.
fn content(d: &Decoded) -> Option<Vec<u8>> {
    match d.kind {
        PayloadKind::Bytes => Some(d.payload.clone()),
        PayloadKind::Image => {
            let img = decompress(&d.payload).ok()?;
            Some(match img.channels {
                Channels::Rgb8 => img.data,
                Channels::Luma8 => img.data.iter().flat_map(|&g| [g, g, g]).collect(),
            })
        }
    }
}

fn decode_first(photo: &SimPhoto) -> Option<Decoded> {
    let view = LumaView::new(photo.width, photo.height, &photo.gray).ok()?;
    let found = decode_photo(&view).ok()?;
    found.into_iter().next().map(|f| f.decoded)
}

/// Downscales by the smallest whole factor that fits [`PREVIEW_MAX`].
fn preview(photo: &SimPhoto) -> GrayJson {
    let (w, h) = (photo.width, photo.height);
    let f = w
        .div_ceil(PREVIEW_MAX.0)
        .max(h.div_ceil(PREVIEW_MAX.1))
        .max(1);
    let (width, height) = (w / f, h / f);
    let px: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| photo.gray[((y * f) * w + x * f) as usize]))
        .collect();
    GrayJson {
        width,
        height,
        gray_b64: B64.encode(px),
    }
}

fn ms_since(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// Encodes and renders the input, for display.
///
/// # Errors
///
/// As [`run`], without the distortion checks.
pub fn encode(input: &LabInput, version: Option<u8>, ecc: &str) -> Result<EncodeReport> {
    let (matrix, _) = encode_input(input, version, ecc)?;
    let pic = matrix.render(&RenderOptions {
        module_px: 4,
        ..RenderOptions::default()
    });
    Ok(EncodeReport {
        version: matrix.version().number(),
        ecc: ecc.into(),
        modules: matrix.size(),
        image: GrayJson {
            width: pic.width,
            height: pic.height,
            gray_b64: B64.encode(&pic.data),
        },
    })
}

/// Runs one trial. `bit_exact` is true only when a code was decoded and its
/// content hashes to the input's hash.
///
/// # Errors
///
/// [`Error::InvalidInput`] for bad base64, an unknown level or a distortion
/// out of range; [`Error::Codec`] for a bad version, an image whose data
/// doesn't match its size, or an input too large for the version.
pub fn run(p: &LabParams) -> Result<LabReport> {
    let t = Instant::now();
    let (matrix, input) = encode_input(&p.input, p.version, &p.ecc)?;
    let encode = ms_since(t);

    let distortion = p.distortion.to_distortion(matrix.size())?;
    let t = Instant::now();
    let photo = photograph(&matrix, &distortion, p.seed);
    let simulate = ms_since(t);

    let t = Instant::now();
    let decoded = decode_first(&photo);
    let decode = ms_since(t);

    let input_sha256 = sha256_hex(&input);
    let output_sha256 = decoded.as_ref().and_then(content).map(|c| sha256_hex(&c));
    Ok(LabReport {
        bit_exact: output_sha256.as_ref() == Some(&input_sha256),
        input_sha256,
        output_sha256,
        version: matrix.version().number(),
        ecc: p.ecc.clone(),
        corrected: decoded.as_ref().map_or(0, |d| d.corrected_symbols),
        erasures: decoded.as_ref().map_or(0, |d| d.erasures),
        timings_ms: Timings {
            encode,
            simulate,
            decode,
        },
        photo: preview(&photo),
    })
}

/// Repeats the trial over `steps` evenly spaced values of `param`, with
/// `trials` different seeds per value, in parallel when the `parallel`
/// feature is on.
///
/// `steps` is limited to 1–[`MAX_SWEEP_STEPS`], and `trials` so that the whole
/// sweep stays within [`MAX_SWEEP_TRIALS`]. `progress` gets each finished
/// point. Setting `cancel` stops the sweep after the trials already running,
/// and drops the unfinished point.
///
/// # Errors
///
/// As [`run`], checked for every value before the first trial.
pub fn sweep(
    p: &LabParams,
    param: SweepParam,
    range: (f64, f64),
    steps: u32,
    trials: u32,
    progress: &dyn Fn(&SweepPoint),
    cancel: &AtomicBool,
) -> Result<SweepReport> {
    let (matrix, input) = encode_input(&p.input, p.version, &p.ecc)?;
    let steps = steps.clamp(1, MAX_SWEEP_STEPS);
    let trials = trials.clamp(1, MAX_SWEEP_TRIALS / steps);
    let values = (0..steps)
        .map(|i| {
            let mut x =
                range.0 + (range.1 - range.0) * f64::from(i) / f64::from((steps - 1).max(1));
            if param == SweepParam::JpegQuality {
                x = x.round();
            }
            let mut d = p.distortion;
            param.set(&mut d, x);
            Ok((x, d.to_distortion(matrix.size())?))
        })
        .collect::<Result<Vec<_>>>()?;

    let mut points = Vec::new();
    for (x, distortion) in values {
        let trial = |seed: u32| {
            !cancel.load(Ordering::Relaxed)
                && decode_first(&photograph(&matrix, &distortion, seed.into()))
                    .and_then(|d| content(&d))
                    .is_some_and(|c| c == input)
        };
        let successes = count_successes(trials, trial);
        if cancel.load(Ordering::Relaxed) {
            return Ok(SweepReport {
                points,
                cancelled: true,
            });
        }
        let point = SweepPoint {
            x,
            successes,
            trials,
        };
        progress(&point);
        points.push(point);
    }
    Ok(SweepReport {
        points,
        cancelled: false,
    })
}

#[cfg(feature = "parallel")]
fn count_successes(trials: u32, trial: impl Fn(u32) -> bool + Sync) -> u32 {
    use rayon::prelude::*;
    (0..trials).into_par_iter().filter(|&s| trial(s)).count() as u32
}

#[cfg(not(feature = "parallel"))]
fn count_successes(trials: u32, trial: impl Fn(u32) -> bool) -> u32 {
    (0..trials).filter(|&s| trial(s)).count() as u32
}
