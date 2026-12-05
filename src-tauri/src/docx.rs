//! Penulis dokumen Word (.docx) asli berbasis XML & Zip.
use std::io::{Cursor, Write};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn runs(text: &str, bold_all: bool, size: Option<u32>) -> String {
    let mut out = String::new();
    for (i, part) in text.split("**").enumerate() {
        if part.is_empty() {
            continue;
        }
        let b = if bold_all || i % 2 == 1 {
            "<w:b/>"
        } else {
            ""
        };
        let sz = size
            .map(|s| format!("<w:sz w:val=\"{s}\"/>"))
            .unwrap_or_default();
        out.push_str(&format!(
            "<w:r><w:rPr>{b}{sz}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
            esc(part)
        ));
    }
    out
}

fn para(inner: &str, ppr: &str) -> String {
    format!("<w:p><w:pPr>{ppr}</w:pPr>{inner}</w:p>")
}

pub fn markdown_to_docx(md: &str) -> Result<Vec<u8>, String> {
    let mut body = String::new();
    for line in md.lines() {
        let s = line.trim();
        if s.is_empty() {
            continue;
        }
        if let Some(t) = s.strip_prefix("# ") {
            body.push_str(&para(
                &runs(t, true, Some(32)),
                "<w:spacing w:after=\"200\"/><w:jc w:val=\"center\"/>",
            ));
        } else if let Some(t) = s.strip_prefix("## ") {
            body.push_str(&para(
                &runs(t, true, Some(26)),
                "<w:keepNext/><w:spacing w:before=\"240\" w:after=\"80\"/>",
            ));
        } else if let Some(t) = s.strip_prefix("### ") {
            body.push_str(&para(
                &runs(t, true, Some(22)),
                "<w:keepNext/><w:spacing w:before=\"160\" w:after=\"60\"/>",
            ));
        } else if let Some(t) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")) {
            body.push_str(&para(
                &runs(&format!("• {t}"), false, None),
                "<w:ind w:left=\"360\" w:hanging=\"240\"/><w:spacing w:after=\"60\"/>",
            ));
        } else {
            body.push_str(&para(&runs(s, false, None), "<w:spacing w:after=\"100\"/>"));
        }
    }

    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document {ns}><w:body>{body}\
         <w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
         <w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>\
         </w:sectPr></w:body></w:document>"
    );
    let styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:styles {ns}><w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:lang w:val=\"id-ID\"/>\
         </w:rPr></w:rPrDefault></w:docDefaults></w:styles>"
    );
    let ct = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
              <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
              <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
              <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
              <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
              <Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
              </Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
                <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
                </Relationships>";
    let drels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
                 <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
                 </Relationships>";

    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in [
        ("[Content_Types].xml", ct),
        ("_rels/.rels", rels),
        ("word/document.xml", doc.as_str()),
        ("word/_rels/document.xml.rels", drels),
        ("word/styles.xml", styles.as_str()),
    ] {
        zw.start_file(name, o.clone()).map_err(|e| e.to_string())?;
        zw.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(zw.finish().map_err(|e| e.to_string())?.into_inner())
}
