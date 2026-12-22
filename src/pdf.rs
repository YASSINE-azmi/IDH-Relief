//! Print-ready card PDFs.
//!
//! The code is embedded as its module grid, one image pixel per module, and
//! scaled by the PDF with interpolation off, so every module prints as a
//! sharp square at the chosen size on any printer. The page carries the short
//! id, the card type, the issuer and the triage color band — never personal
//! data.

use crate::card::{BuiltCard, TriageCategory};
use crate::{Error, Result};
use idh_smc::{Matrix, decode_matrix};
use std::fmt::Write as _;

/// Paper size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSize {
    /// 148 × 210 mm.
    A5,
    /// 210 × 297 mm.
    A4,
}

impl PageSize {
    /// Width and height in PDF points (1/72 inch).
    #[must_use]
    pub fn points(self) -> (f32, f32) {
        match self {
            Self::A5 => (419.53, 595.28),
            Self::A4 => (595.28, 841.89),
        }
    }
}

const QUIET: usize = 4;
const MODULE_MAX_MM: f32 = 0.65;
const MODULE_MIN_MM: f32 = 0.55;
const A5_CODE_MM: f32 = 138.0;
const A4_CODE_MM: f32 = 190.0;
const PT_PER_MM: f32 = 72.0 / 25.4;
/// Left edge of the text when the code is narrower than the page.
const TEXT_MARGIN: f32 = 30.0;
/// Longest issuer line: ordinary capitals of this length still fit an A5 page.
const LINE_CHARS: usize = 44;

/// Page and module size for a code version: A5 when the code and its
/// 4-module quiet zone fit 138 mm at 0.55–0.65 mm per module, else A4
/// (190 mm). Modules are as large as the page allows, up to 0.65 mm.
#[must_use]
pub fn page_for(version: u8) -> (PageSize, f32) {
    let v = usize::from(version.clamp(1, idh_smc::VERSION_MAX));
    let modules = (21 + 4 * (v - 1) + 2 * QUIET) as f32;
    let a5 = (A5_CODE_MM / modules).min(MODULE_MAX_MM);
    if a5 >= MODULE_MIN_MM {
        return (PageSize::A5, a5);
    }
    // Version 80 is 345 modules with the quiet zone: 190 / 345 ≈ 0.551 mm.
    (PageSize::A4, (A4_CODE_MM / modules).min(MODULE_MAX_MM))
}

/// What the page prints beside the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintMeta {
    /// "Person card" or "Household card".
    pub kind_label: String,
    /// The issuing team, clinic or shelter.
    pub issuer: String,
    /// Triage category, printed as a color band.
    pub triage: Option<TriageCategory>,
}

/// The code with its quiet zone as 8-bit gray pixels, one per module.
fn module_pixels(m: &Matrix) -> (usize, Vec<u8>) {
    let side = m.size() + 2 * QUIET;
    let mut px = vec![255u8; side * side];
    for y in 0..m.size() {
        for x in 0..m.size() {
            if m.get(x, y) {
                px[(y + QUIET) * side + x + QUIET] = 0;
            }
        }
    }
    (side, px)
}

/// Reads the pixels back into a matrix and checks it decodes to the same
/// payload as `expected`.
fn verify(side: usize, px: &[u8], expected: &Matrix) -> Result<()> {
    let n = side - 2 * QUIET;
    let modules = (0..n * n)
        .map(|i| px[(i / n + QUIET) * side + i % n + QUIET] < 128)
        .collect();
    let read = Matrix::from_modules(n, modules)?;
    let ok = matches!(
        (decode_matrix(&read), decode_matrix(expected)),
        (Ok(a), Ok(b)) if a.payload == b.payload
    );
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidInput(
            "the printed code did not decode back; card not printed".into(),
        ))
    }
}

/// Text in a PDF string: Latin-1 printable characters only (others become
/// `?`, since the standard font has no other glyphs), with `\`, `(` and `)`
/// escaped.
fn pdf_text(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\\' | '(' | ')' => format!("\\{c}"),
            ' '..='~' | '\u{a0}'..='\u{ff}' => c.to_string(),
            _ => "?".into(),
        })
        .collect()
}

/// Breaks `s` at spaces (or inside longer words) into lines of at most
/// [`LINE_CHARS`] characters. Three lines fit under every code; the rest of a
/// longer text is left out.
fn wrap(s: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in s.split_whitespace() {
        let chars: Vec<char> = word.chars().collect();
        for piece in chars.chunks(LINE_CHARS) {
            let last = lines.len() - 1;
            let used = lines[last].chars().count();
            if used == 0 {
                lines[last].extend(piece);
            } else if used + 1 + piece.len() <= LINE_CHARS {
                lines[last].push(' ');
                lines[last].extend(piece);
            } else {
                lines.push(piece.iter().collect());
            }
        }
    }
    lines.truncate(3);
    lines
}

/// A one-page, uncompressed PDF for `card`. The embedded code is decoded back
/// before it is written.
///
/// # Errors
///
/// [`Error::InvalidInput`] if the embedded code doesn't decode back to the
/// card's payload.
pub fn card_pdf(card: &BuiltCard, meta: &PrintMeta) -> Result<Vec<u8>> {
    let (side, px) = module_pixels(&card.matrix);
    verify(side, &px, &card.matrix)?;

    let (page, module_mm) = page_for(card.version);
    let (pw, ph) = page.points();
    let code_pt = side as f32 * module_mm * PT_PER_MM;
    let (x, y) = ((pw - code_pt) / 2.0, ph - 40.0 - code_pt);
    let text_x = x.min(TEXT_MARGIN);

    let mut content = String::new();
    let _ = writeln!(
        content,
        "q {code_pt:.3} 0 0 {code_pt:.3} {x:.3} {y:.3} cm /Code Do Q"
    );
    let mut line = y - 28.0;
    let text = |c: &mut String, size: u8, at: f32, s: &str| {
        let _ = writeln!(
            c,
            "BT /F1 {size} Tf {text_x:.3} {at:.3} Td ({}) Tj ET",
            pdf_text(s)
        );
    };
    text(&mut content, 20, line, &card.short_id);
    line -= 20.0;
    text(
        &mut content,
        11,
        line,
        &format!(
            "{} · {} · version {}",
            meta.kind_label,
            match card.tier {
                crate::card::Tier::Standard => "Standard",
                crate::card::Tier::Full => "Full",
            },
            card.version
        ),
    );
    line -= 16.0;
    if !meta.issuer.is_empty() {
        for part in wrap(&format!("Issued by {}", meta.issuer)) {
            text(&mut content, 11, line, &part);
            line -= 16.0;
        }
    }
    if let Some(t) = meta.triage {
        let (rgb, label) = match t {
            TriageCategory::Immediate => ("0.85 0.1 0.1", "IMMEDIATE (red)"),
            TriageCategory::Delayed => ("0.95 0.8 0.1", "DELAYED (yellow)"),
            TriageCategory::Minor => ("0.1 0.6 0.2", "MINOR (green)"),
            TriageCategory::Expectant => ("0 0 0", "EXPECTANT (black)"),
        };
        line -= 22.0;
        let _ = writeln!(
            content,
            "q {rgb} rg {text_x:.3} {line:.3} {:.3} 22 re f Q",
            pw - 2.0 * text_x
        );
        text(&mut content, 9, line - 12.0, &format!("Triage: {label}"));
    }

    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec());
    objects.push(
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /Font << /F1 4 0 R >> /XObject << /Code 5 0 R >> >> /Contents 6 0 R >>"
        )
        .into_bytes(),
    );
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    let mut image = format!(
        "<< /Type /XObject /Subtype /Image /Width {side} /Height {side} /ColorSpace /DeviceGray /BitsPerComponent 8 /Interpolate false /Length {} >>\nstream\n",
        px.len()
    )
    .into_bytes();
    image.extend_from_slice(&px);
    image.extend_from_slice(b"\nendstream");
    objects.push(image);
    let content = latin1(&content);
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend_from_slice(&content);
    stream.extend_from_slice(b"\nendstream");
    objects.push(stream);

    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for off in offsets {
        let _ = writeln!(table, "{off:010} 00000 n ");
    }
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(table.as_bytes());
    Ok(out)
}

/// The content stream as `WinAnsi` bytes (Latin-1 covers the characters
/// [`pdf_text`] keeps; `·` is 0xB7 in both).
fn latin1(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_rejects_a_bad_render() {
        let m = idh_smc::Encoder::new().encode_bytes(&[1; 200]).unwrap();
        let (side, mut px) = module_pixels(&m);
        assert!(verify(side, &px, &m).is_ok());
        // Wipe a large block of the code: more damage than its parity covers.
        let n = side - 2 * QUIET;
        for y in QUIET..QUIET + n / 2 {
            for x in QUIET..side - QUIET {
                px[y * side + x] = 255;
            }
        }
        assert!(verify(side, &px, &m).is_err());
    }

    #[test]
    fn long_issuer_wraps() {
        assert_eq!(wrap("Issued by Clinic 3"), ["Issued by Clinic 3"]);
        let long = format!("Issued by {} {}", "Mobile clinic".repeat(2), "W".repeat(60));
        let lines = wrap(&long);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| l.chars().count() <= LINE_CHARS));
        assert_eq!(lines.concat().replace(' ', ""), long.replace(' ', ""));
    }

    #[test]
    fn text_is_escaped_and_latin1() {
        assert_eq!(pdf_text("a(b)\\c"), "a\\(b\\)\\\\c");
        assert_eq!(pdf_text("Hélène 👵"), "Hélène ?");
    }
}
