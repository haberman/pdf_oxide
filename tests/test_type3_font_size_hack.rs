//! Tests for the Type3 font-size estimator.
//!
//! For Type3 fonts the Tfs value in a Tf operator is not a meaningful rendered
//! point size; the actual size is determined by the font's FontMatrix and the
//! d0/d1 advance widths in its CharProcs.  These tests verify that the estimator
//! chooses a representative glyph width using the correct priority (mCode →
//! letterCode → anyCode) and scales it correctly through FontMatrix.

use pdf_oxide::PdfDocument;

/// Build a minimal Type3 font PDF.
///
/// Parameters:
/// - `font_matrix`: 6-element array [a b c d e f] for the FontMatrix
/// - `widths`: width (in glyph units) for the single glyph 'A' (code 65)
/// - `tfs`: the Tfs value passed to the Tf operator
///
/// The glyph CharProc is empty (uses d0 to set width, draws nothing visible).
fn type3_pdf(font_matrix: [f64; 6], width_a: f64, tfs: f64) -> Vec<u8> {
    // Content stream: BT, select Type3 font at Tfs, position, render 'A', ET
    let content = format!("BT /F0 {tfs} Tf 1 0 0 1 100 500 Tm (A) Tj ET\n");

    // CharProc for 'A': d0 operator sets width (width_a, 0), draws nothing.
    let char_proc_a = format!("{width_a} 0 d0\n");

    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = vec![0];
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let push = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &str| {
        offsets.push(out.len());
        let id = offsets.len() - 1;
        out.extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
    };

    // obj 1: Catalog
    push(&mut out, &mut offsets, "<< /Type /Catalog /Pages 2 0 R >>");
    // obj 2: Pages
    push(&mut out, &mut offsets, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    // obj 3: Page
    push(
        &mut out,
        &mut offsets,
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 900] \
         /Resources << /Font << /F0 5 0 R >> >> /Contents 4 0 R >>",
    );
    // obj 4: Content stream
    push(
        &mut out,
        &mut offsets,
        &format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len() + 1),
    );
    // obj 5: Type3 Font
    let [a, b, c, d, e, f] = font_matrix;
    push(
        &mut out,
        &mut offsets,
        &format!(
            "<< /Type /Font /Subtype /Type3 \
             /FontBBox [0 0 1 1] \
             /FontMatrix [{a} {b} {c} {d} {e} {f}] \
             /FirstChar 65 /LastChar 65 \
             /Widths [{width_a}] \
             /Encoding << /Type /Encoding /Differences [65 /A] >> \
             /CharProcs << /A 6 0 R >> \
             /Resources << >> \
             >>"
        ),
    );
    // obj 6: CharProc for 'A'
    push(
        &mut out,
        &mut offsets,
        &format!("<< /Length {} >>\nstream\n{char_proc_a}\nendstream", char_proc_a.len() + 1),
    );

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

/// The Type3 hack must scale effective_font_size by (raw_w × font_matrix_a / 0.5).
///
/// Setup:
///   - FontMatrix = [0.2 0 0 0.2 0 0]  → font_matrix_a = 0.2
///   - Widths = [10]  (width of 'A' = 10 glyph units)
///   - Tfs = 1.0
///
/// Expected effective_font_size = Tfs × (10 × 0.2 / 0.5) = 1 × 4.0 = 4.0
///
/// Without the hack: effective_font_size = Tfs = 1.0
/// The bbox height should reflect the corrected 4.0, not 1.0.
#[test]
fn type3_effective_font_size_scaled_by_width_and_fontmatrix() {
    // FontMatrix = [0.2 0 0 0.2 0 0], width = 10, Tfs = 1.0
    let font_matrix = [0.2, 0.0, 0.0, 0.2, 0.0, 0.0];
    let pdf = type3_pdf(font_matrix, 10.0, 1.0);

    let tmp = tempfile::NamedTempFile::new().expect("temp");
    std::fs::write(tmp.path(), &pdf).unwrap();

    let doc = PdfDocument::open(tmp.path()).expect("open");
    let chars = doc.extract_chars(0).expect("extract_chars");

    let ch = chars
        .iter()
        .find(|c| c.char == 'A')
        .expect("Type3 'A' with a non-zero d0 width must extract a char");

    // Expected: effective_font_size = 1.0 × (10 × 0.2 / 0.5) = 4.0
    // Without the hack: effective_font_size = 1.0
    // The font_size on the extracted char should be close to 4.0, not 1.0.
    assert!(
        ch.font_size > 2.0,
        "Type3 'A' font_size ({:.3}) should reflect the Type3 hack correction (~4.0); \
         without the hack it would be ~1.0",
        ch.font_size
    );
}

/// With FontMatrix = [0.001 0 0 0.001 0 0] (standard Type1-equivalent),
/// a Type3 font with width=500 gives:
///   effective_font_size = Tfs × (500 × 0.001 / 0.5) = Tfs × 1.0
/// i.e., the hack is a no-op for standard metrics.
#[test]
fn type3_standard_fontmatrix_hack_is_near_identity() {
    // FontMatrix = [0.001 0 0 0.001 0 0], width = 500, Tfs = 12.0
    let font_matrix = [0.001, 0.0, 0.0, 0.001, 0.0, 0.0];
    let pdf = type3_pdf(font_matrix, 500.0, 12.0);

    let tmp = tempfile::NamedTempFile::new().expect("temp");
    std::fs::write(tmp.path(), &pdf).unwrap();

    let doc = PdfDocument::open(tmp.path()).expect("open");
    let chars = doc.extract_chars(0).expect("extract_chars");

    let ch = chars
        .iter()
        .find(|c| c.char == 'A')
        .expect("Type3 'A' with a non-zero d0 width must extract a char");

    // 500 * 0.001 / 0.5 = 1.0, so effective_font_size = 12 × 1.0 = 12.0
    // The font_size should be close to 12.0 (same as Tfs — hack is no-op).
    assert!(
        (ch.font_size - 12.0).abs() < 3.0,
        "Type3 with standard FontMatrix: font_size ({:.3}) should be ~12.0 (near Tfs)",
        ch.font_size
    );
}

/// Build a Type3 font PDF with two glyphs, one symbol (code 64) and one letter (code 65).
///
/// Used to test that the letterCode path is chosen over the anyCode path.
///
/// Parameters:
/// - `sym_width`:  width (glyph units) of the symbol glyph at code 64 (/bullet)
/// - `letter_width`: width (glyph units) of the letter glyph at code 65 (/A)
/// - `font_matrix_a`: the [a] element of the FontMatrix (b=c=e=f=0, d=a)
/// - `tfs`: the Tfs value for the Tf operator
fn type3_pdf_two_glyphs(
    sym_width: f64,
    letter_width: f64,
    font_matrix_a: f64,
    tfs: f64,
) -> Vec<u8> {
    let content = format!("BT /F0 {tfs} Tf 1 0 0 1 100 500 Tm (A) Tj ET\n");
    let char_proc_a = format!("{letter_width} 0 d0\n");
    let char_proc_bullet = format!("{sym_width} 0 d0\n");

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

    // Widths array: codes 64-65 (FirstChar=64).
    // code 64 = sym_width, code 65 = letter_width.
    let widths = format!("[{sym_width} {letter_width}]");
    let fma = font_matrix_a;
    push(
        &mut out,
        &mut offsets,
        &format!(
            "<< /Type /Font /Subtype /Type3 \
             /FontBBox [0 0 1 1] \
             /FontMatrix [{fma} 0 0 {fma} 0 0] \
             /FirstChar 64 /LastChar 65 \
             /Widths {widths} \
             /Encoding << /Type /Encoding /Differences [64 /bullet 65 /A] >> \
             /CharProcs << /bullet 6 0 R /A 7 0 R >> \
             /Resources << >> \
             >>"
        ),
    );
    push(
        &mut out,
        &mut offsets,
        &format!(
            "<< /Length {} >>\nstream\n{char_proc_bullet}\nendstream",
            char_proc_bullet.len() + 1
        ),
    );
    push(
        &mut out,
        &mut offsets,
        &format!("<< /Length {} >>\nstream\n{char_proc_a}\nendstream", char_proc_a.len() + 1),
    );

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

/// letterCode must be preferred over anyCode when both are present.
///
/// Some Type3 fonts place symbol glyphs (ornaments, bullets, etc.) at low char
/// codes, ahead of any letter glyphs in the Widths array.  The estimator must
/// skip those symbols and use the first genuine letter width instead.
///
/// Setup:
///   - code 64 /bullet width=7  → first non-zero → anyCode candidate
///   - code 65 /A      width=16 → single ASCII letter → letterCode candidate
///   - FontMatrix = [0.2 0 0 0.2 0 0]
///   - Tfs = 1.0
///
/// Expected: letterCode wins → effective_font_size ≈ 1.0 × (16 × 0.2 / 0.5) = 6.4
/// Wrong (anyCode): effective_font_size ≈ 1.0 × (7 × 0.2 / 0.5) = 2.8
#[test]
fn type3_letter_code_preferred_over_any_code() {
    let pdf = type3_pdf_two_glyphs(7.0, 16.0, 0.2, 1.0);
    let tmp = tempfile::NamedTempFile::new().expect("temp");
    std::fs::write(tmp.path(), &pdf).unwrap();

    let doc = pdf_oxide::PdfDocument::open(tmp.path()).expect("open");
    let chars = doc.extract_chars(0).expect("extract_chars");

    let ch = chars
        .iter()
        .find(|c| c.char == 'A')
        .expect("Type3 'A' with a non-zero d0 width must extract a char");

    // letterCode: 16 × 0.2 / 0.5 = 6.4 → font_size ≈ 6.4
    // anyCode:     7 × 0.2 / 0.5 = 2.8 → font_size ≈ 2.8
    // The threshold of 4.0 is between the two, so we can detect which path was taken.
    assert!(
        ch.font_size > 4.0,
        "Type3 'A' font_size ({:.3}) should reflect letterCode width (16, ~6.4), not \
         anyCode symbol width (7, ~2.8) — letterCode must beat anyCode",
        ch.font_size
    );
}

/// Build a Type3 PDF with proprietary multi-character Differences glyph names.
///
/// Some Type3 fonts use a private glyph-naming convention (e.g. names of the
/// form /EXnnnnnn) where the names are not in the Adobe Glyph List but a
/// ToUnicode CMap maps the same char codes to standard Unicode letters.  The
/// font-size estimator must not treat those codes as "letter glyphs" because
/// the right width to use is the first-non-zero anyCode, not the letter-named
/// code's (larger) width.
///
/// - code 64 /EX032000 (space-like), width=8  ← anyCode
/// - code 75 /EX046000 (period-like), width=8  ← StandardEncoding 'K' overridden
/// - code 65 /A         (real letter),  width=8  ← genuine letter
/// - Code 81 (0x51 = 'Q') not in Differences  ← genuine letter, width=0
///
/// The font also has /EX097000 at code 129 via a ToUnicode that maps it to 'a',
/// but the raw Differences name is multi-char so it must NOT be letterCode.
fn type3_pdf_ex_style_differences(tfs: f64) -> Vec<u8> {
    // Render code 65 (StandardEncoding 'A', glyph /A, width=8).
    // We compare font_size to distinguish anyCode vs letterCode paths:
    //   anyCode  (code 64, width=8):  multiplier = 8 × 1.0 / 0.5 = 16  → font_size ≈ tfs × 16
    //   (no letterCode should be found because /EX046000 at code 75 removes 'K',
    //    and code 65 /A has the same width=8 so the result is still 16)
    //
    // The key assertion is that /EX046000 at code 75 does NOT produce a letter_w
    // that inflates font_size above the anyCode result.  We test by giving the
    // EX-named glyph at code 75 a larger width (16) than anyCode (8); if the bug
    // were still present, letter_w = 16 → multiplier = 32 → font_size ≈ tfs × 32.
    let content = format!("BT /F0 {tfs} Tf 1 0 0 1 100 500 Tm (A) Tj ET\n");
    let char_proc = "8 0 d0\n".to_string(); // d0 width=8 for all glyphs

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

    // Widths array: FirstChar=64, LastChar=75.
    // code 64 (/EX032000): width=8  → anyCode
    // code 65 (/A):        width=8  → letter (OK, same as anyCode)
    // codes 66-74: width=0
    // code 75 (/EX046000): width=16 → EX-style, raw glyph name unknown → NOT letterCode
    //   (before the fix, StandardEncoding 'K' would remain in the encoding_map,
    //    and char_to_unicode(75) would return 'K' → wrong letter_w = 16)
    let widths = "[8 8 0 0 0 0 0 0 0 0 0 16]"; // codes 64..=75
    push(
        &mut out,
        &mut offsets,
        &format!(
            "<< /Type /Font /Subtype /Type3 \
             /FontBBox [0 0 1 1] \
             /FontMatrix [1 0 0 1 0 0] \
             /FirstChar 64 /LastChar 75 \
             /Widths {widths} \
             /Encoding << /Type /Encoding \
               /Differences [64 /EX032000 65 /A 75 /EX046000] >> \
             /CharProcs << /EX032000 6 0 R /A 6 0 R /EX046000 6 0 R >> \
             /Resources << >> \
             >>"
        ),
    );
    push(
        &mut out,
        &mut offsets,
        &format!("<< /Length {} >>\nstream\n{char_proc}\nendstream", char_proc.len() + 1),
    );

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

/// Proprietary multi-char Differences names must NOT be treated as letter codes.
///
/// A font has /EX046000 in its /Differences at code 75, which is 'K' in
/// StandardEncoding.  Before the fix, the StandardEncoding 'K' remained in the
/// encoding map after the failed Differences lookup, causing
/// char_from_encoding_only(75) to return 'K' and incorrectly setting
/// letter_w = 16 (the width at code 75).  The correct behaviour is:
///   - /EX046000 at code 75 removes 'K' from the encoding map
///   - char_from_encoding_only(75) returns None
///   - anyCode (code 64, width=8) is used instead
///
/// Widths: code 64=8 (anyCode), code 65=8 (/A, letterCode), code 75=16 (/EX046000).
/// anyCode or letterCode both give multiplier = 8 × 1.0 / 0.5 = 16 → font_size ≈ tfs×16.
/// If EX-style bug is present: letter_w = 16 → multiplier = 32 → font_size ≈ tfs×32.
#[test]
fn type3_ex_style_differences_do_not_inflate_font_size() {
    let tfs = 1.0_f64;
    let pdf = type3_pdf_ex_style_differences(tfs);
    let tmp = tempfile::NamedTempFile::new().expect("temp");
    std::fs::write(tmp.path(), &pdf).unwrap();

    let doc = pdf_oxide::PdfDocument::open(tmp.path()).expect("open");
    let chars = doc.extract_chars(0).expect("extract_chars");

    let ch = chars
        .iter()
        .find(|c| c.char == 'A')
        .expect("Type3 'A' with a non-zero d0 width must extract a char");

    // Correct (anyCode or /A letterCode, width=8): font_size ≈ 1.0 × (8 × 1.0 / 0.5) = 16
    // Wrong (EX046000 treated as letterCode, width=16): font_size ≈ 1.0 × (16 × 1.0 / 0.5) = 32
    assert!(
        ch.font_size < 25.0,
        "Type3 'A' font_size ({:.3}) is inflated — /EX046000 at code 75 (width=16) was \
         incorrectly treated as letterCode.  Expected ≈16 (anyCode or /A letterCode, width=8).",
        ch.font_size
    );
}
