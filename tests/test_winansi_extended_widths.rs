//! Extends standard-14 font width coverage to WinAnsi codes 130-255 (minus
//! the punctuation codes `winansi_punctuation_width` already special-cases).
//!
//! Before this fix, `std14_width` stopped at code 126; any WinAnsi code above
//! that — accented Latin letters, ©, ®, fractions, etc. — fell back to the
//! generic `default_width` (550 units), producing noticeably wrong advances
//! for any Standard-14 font text using extended WinAnsi punctuation.

use pdf_oxide::PdfDocument;

fn pdf_with_string_bytes(
    base_font: &str,
    encoding: &str,
    raw_bytes: &[u8],
    font_size: f32,
) -> Vec<u8> {
    let hex_str: String = raw_bytes.iter().map(|b| format!("{:02X}", b)).collect();
    let content = format!("BT /F0 {font_size} Tf 1 0 0 1 100 500 Tm <{hex_str}> Tj ET\n");
    let font_dict =
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{base_font} /Encoding /{encoding} >>");

    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = vec![0];
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let push = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &str| {
        offsets.push(out.len());
        let id = offsets.len() - 1;
        out.extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
    };

    push(&mut out, &mut offsets, "<< /Type /Catalog /Pages 2 0 R >>");
    push(&mut out, &mut offsets, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    push(
        &mut out,
        &mut offsets,
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 900] \
         /Resources << /Font << /F0 5 0 R >> >> /Contents 4 0 R >>",
    );
    push(
        &mut out,
        &mut offsets,
        &format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len() + 1),
    );
    push(&mut out, &mut offsets, &font_dict);

    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", offsets.len()).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for &off in &offsets[1..] {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    out
}

fn first_char_advance(base_font: &str, encoding: &str, code: u8) -> f32 {
    let pdf = pdf_with_string_bytes(base_font, encoding, &[code], 1000.0);
    let tmp = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(tmp.path(), &pdf).unwrap();
    let doc = PdfDocument::open(tmp.path()).expect("open");
    let chars = doc.extract_chars(0).expect("extract_chars");
    assert!(!chars.is_empty(), "expected at least one char for code {code}");
    chars[0].advance_width
}

/// WinAnsi 169 (©) in Helvetica: AFM width 737, not the 550-unit default.
#[test]
fn helvetica_copyright_sign_uses_afm_width() {
    let w = first_char_advance("Helvetica", "WinAnsiEncoding", 169);
    assert!((w - 737.0).abs() < 2.0, "expected 737 (Adobe Core-14 AFM), got {w:.1}");
}

/// WinAnsi 233 (é) in Times-Roman: AFM width 444, not the 550-unit default.
#[test]
fn times_roman_eacute_uses_afm_width() {
    let w = first_char_advance("Times-Roman", "WinAnsiEncoding", 233);
    assert!((w - 444.0).abs() < 2.0, "expected 444 (Adobe Core-14 AFM), got {w:.1}");
}

/// WinAnsi 174 (®) in Helvetica-Bold: AFM width 737.
#[test]
fn helvetica_bold_registered_sign_uses_afm_width() {
    let w = first_char_advance("Helvetica-Bold", "WinAnsiEncoding", 174);
    assert!((w - 737.0).abs() < 2.0, "expected 737 (Adobe Core-14 AFM), got {w:.1}");
}

/// WinAnsi 169 (©) in Times-Bold: AFM width 747.
#[test]
fn times_bold_copyright_sign_uses_afm_width() {
    let w = first_char_advance("Times-Bold", "WinAnsiEncoding", 169);
    assert!((w - 747.0).abs() < 2.0, "expected 747 (Adobe Core-14 AFM), got {w:.1}");
}

/// WinAnsi 169 (©) in Times-Italic: AFM width 760.
#[test]
fn times_italic_copyright_sign_uses_afm_width() {
    let w = first_char_advance("Times-Italic", "WinAnsiEncoding", 169);
    assert!((w - 760.0).abs() < 2.0, "expected 760 (Adobe Core-14 AFM), got {w:.1}");
}

/// WinAnsi 169 (©) in Times-BoldItalic: AFM width 747.
#[test]
fn times_bold_italic_copyright_sign_uses_afm_width() {
    let w = first_char_advance("Times-BoldItalic", "WinAnsiEncoding", 169);
    assert!((w - 747.0).abs() < 2.0, "expected 747 (Adobe Core-14 AFM), got {w:.1}");
}

/// The extension must not fire for non-WinAnsi encodings: MacRoman places a
/// different glyph at the same byte, so code 169 there must still fall back
/// to default_width (550) rather than borrowing the WinAnsi © width (737).
#[test]
fn mac_roman_encoding_does_not_get_winansi_width() {
    let w = first_char_advance("Helvetica", "MacRomanEncoding", 169);
    assert!(
        (w - 550.0).abs() < 10.0,
        "MacRomanEncoding code 169 should use default_width (~550), not WinAnsi © width (737); got {w:.1}"
    );
}
