//! PDF certificate generation (A4, built-in Type1 fonts, vector QR code)

use crate::qr_code::encode_qr;
use crate::{CertError, Result};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};

const PAGE_W_MM: f32 = 210.0;
const PAGE_H_MM: f32 = 297.0;
const MARGIN_MM: f32 = 20.0;
const MM_TO_PT: f32 = 72.0 / 25.4;
/// Payload lines printed before truncating; the signed JSON stays the source of truth.
const MAX_PAYLOAD_LINES: usize = 45;

fn push_text(
    ops: &mut Vec<Operation>,
    font_key: &str,
    size_pt: f32,
    x_mm: f32,
    y_mm: f32,
    text: &str,
) {
    ops.push(Operation::new("BT", vec![]));
    ops.push(Operation::new("Tf", vec![font_key.into(), size_pt.into()]));
    ops.push(Operation::new(
        "Td",
        vec![(x_mm * MM_TO_PT).into(), (y_mm * MM_TO_PT).into()],
    ));
    ops.push(Operation::new("Tj", vec![Object::string_literal(text)]));
    ops.push(Operation::new("ET", vec![]));
}

/// Render a one-page certificate: title, `signature_hex` as text and as a QR code,
/// and the start of the pretty-printed payload.
pub fn generate_certificate_pdf(
    payload: &serde_json::Value,
    signature_hex: &str,
) -> Result<Vec<u8>> {
    let pdf_err = |e: lopdf::Error| CertError::PdfGen(e.to_string());

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();

    let bold_font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica-Bold",
    });
    let mono_font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Courier",
    });

    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => bold_font_id,
            "F2" => mono_font_id,
        },
    });

    let mut ops = Vec::new();

    push_text(
        &mut ops,
        "F1",
        22.0,
        MARGIN_MM,
        PAGE_H_MM - 30.0,
        "HWCert Certificate",
    );

    // Signature, wrapped to fit beside the QR code.
    push_text(
        &mut ops,
        "F1",
        10.0,
        MARGIN_MM,
        PAGE_H_MM - 42.0,
        "Ed25519 signature:",
    );
    let sig_chars: Vec<char> = signature_hex.chars().collect();
    for (i, chunk) in sig_chars.chunks(32).enumerate() {
        let line: String = chunk.iter().collect();
        push_text(
            &mut ops,
            "F2",
            9.0,
            MARGIN_MM,
            PAGE_H_MM - 48.0 - i as f32 * 4.5,
            &line,
        );
    }

    // QR code of the signature, top right, one filled square per dark module.
    let qr = encode_qr(signature_hex)?;
    let qr_side = 50.0_f32;
    let module = qr_side / qr.size() as f32;
    let module_pt = module * MM_TO_PT;
    let (qr_x, qr_top) = (PAGE_W_MM - MARGIN_MM - qr_side, PAGE_H_MM - 22.0);
    let mut has_dark_modules = false;
    for y in 0..qr.size() {
        for x in 0..qr.size() {
            if qr.get_module(x, y) {
                let lx_pt = (qr_x + x as f32 * module) * MM_TO_PT;
                let by_pt = (qr_top - (y + 1) as f32 * module) * MM_TO_PT;
                ops.push(Operation::new(
                    "re",
                    vec![
                        lx_pt.into(),
                        by_pt.into(),
                        module_pt.into(),
                        module_pt.into(),
                    ],
                ));
                has_dark_modules = true;
            }
        }
    }
    if has_dark_modules {
        ops.push(Operation::new("f", vec![]));
    }

    // Payload.
    let mut y = PAGE_H_MM - 85.0;
    push_text(&mut ops, "F1", 10.0, MARGIN_MM, y, "Signed payload:");
    let pretty = serde_json::to_string_pretty(payload)?;
    let lines: Vec<&str> = pretty.lines().collect();
    for line in lines.iter().take(MAX_PAYLOAD_LINES) {
        y -= 4.0;
        let clipped: String = line.chars().take(95).collect();
        push_text(&mut ops, "F2", 7.0, MARGIN_MM, y, &clipped);
    }
    if lines.len() > MAX_PAYLOAD_LINES {
        y -= 5.0;
        let note = format!(
            "... {} more lines; see the JSON certificate",
            lines.len() - MAX_PAYLOAD_LINES
        );
        push_text(&mut ops, "F2", 7.0, MARGIN_MM, y, &note);
    }

    let content = Content { operations: ops };
    let encoded_stream = content.encode().map_err(pdf_err)?;
    let content_id = doc.add_object(Stream::new(dictionary! {}, encoded_stream));

    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
    });

    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => 1,
        "Resources" => resources_id,
        "MediaBox" => vec![
            0.into(),
            0.into(),
            (PAGE_W_MM * MM_TO_PT).into(),
            (PAGE_H_MM * MM_TO_PT).into(),
        ],
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    let mut out = Vec::new();
    doc.save_to(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_pdf() {
        let pdf = generate_certificate_pdf(
            &serde_json::json!({"cpu": "test"}),
            "ab".repeat(64).as_str(),
        )
        .unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1000);
        let parsed = Document::load_mem(&pdf).expect("generated PDF should parse cleanly");
        assert_eq!(parsed.get_pages().len(), 1);
    }
}
