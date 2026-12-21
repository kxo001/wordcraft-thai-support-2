//! Format Project Report (`report.format`): a hand-formatted document comes out as a tidy Thai
//! project report, in one undo step, and exports to a .docx whose Thai text takes the report font.

use std::sync::Arc;

use serde_json::json;
use wordcraft_doc::{Block, Document};

use crate::Session;

/// A document typed by hand: Enter pressed for spacing, a font and size set on every run, a
/// chapter title, a numbered section and a body paragraph.
fn messy() -> Document {
    let mut doc = Document::from_text("บทที่ 1\n\n\nบทนำ\n\n1.1 ความเป็นมา\n\nโครงงานนี้พัฒนาโปรแกรมจัดเอกสาร\n");
    for b in &mut doc.body {
        if let Block::Para(p) = Arc::make_mut(b) {
            let len = p.text.len();
            if len > 0 {
                p.format(0, len, &|c| {
                    c.font = Some("Arial".into());
                    c.size = Some(11.0);
                })
                .unwrap();
            }
            p.props.indent_left = Some(20.0);
            p.props.space_after = Some(30.0);
        }
    }
    doc
}

fn paragraphs(doc: &Document) -> Vec<(String, Option<String>)> {
    doc.body.iter().filter_map(|b| b.as_para()).map(|p| (p.text.clone(), p.props.style.clone())).collect()
}

#[test]
fn a_hand_formatted_document_becomes_a_tidy_project_report() {
    let mut s = Session::new(messy());
    let r = s.run("report.format", &json!({})).unwrap();
    assert!(r["removedEmptyParagraphs"].as_u64().unwrap() >= 3);

    let paras = paragraphs(&s.doc);
    // Spacing paragraphs are gone: no empty paragraph sits between two with text.
    for w in paras.windows(3) {
        assert!(!(w[1].0.is_empty() && !w[0].0.is_empty() && !w[2].0.is_empty()), "{paras:?}");
    }
    let style_of = |text: &str| paras.iter().find(|(t, _)| t == text).and_then(|(_, st)| st.clone());
    assert_eq!(style_of("บทที่ 1").as_deref(), Some("Heading1"));
    assert_eq!(style_of("1.1 ความเป็นมา").as_deref(), Some("Heading2"));
    assert_eq!(style_of("โครงงานนี้พัฒนาโปรแกรมจัดเอกสาร"), None, "a sentence stays body text");

    // The direct fonts and spacing no longer fight the styles.
    for b in &s.doc.body {
        if let Some(p) = b.as_para() {
            assert!(p.props.indent_left.is_none() && p.props.space_after.is_none());
            assert!(p.runs.iter().all(|r| r.props.font.is_none() && r.props.size.is_none()));
        }
    }
    let normal = s.doc.styles.get("Normal").unwrap();
    assert_eq!(normal.chr.font.as_deref(), Some("TH Sarabun New"));
    assert_eq!(normal.chr.size, Some(16.0));
    assert_eq!(normal.chr.size_cs, Some(16.0), "Thai text takes the same size");
    // A4, with the bound-report margins: wider on the left than on the right.
    let page = &s.doc.last_section;
    assert!((page.page_w - 595.3).abs() < 1.0 && (page.page_h - 841.9).abs() < 1.0);
    assert!(page.margin_left > page.margin_right);
    // Page numbers: the header has a PAGE field, right-aligned, and formatting again adds no second.
    let header = s.doc.last_section.headers.default.expect("a header was made");
    let has_page = |doc: &Document| {
        doc.story(wordcraft_doc::StoryRef::Part(header)).is_some_and(|blocks| {
            blocks.iter().filter_map(|b| b.as_para()).any(|p| {
                p.props.align == Some(wordcraft_doc::props::Align::Right)
                    && p.objects.iter().any(|o| matches!(o, wordcraft_doc::InlineObject::Field { instr, .. } if instr.trim() == "PAGE"))
            })
        })
    };
    assert!(has_page(&s.doc));
    s.run("report.format", &json!({})).unwrap();
    let pages = s.doc.story(wordcraft_doc::StoryRef::Part(header)).unwrap().iter().filter_map(|b| b.as_para()).flat_map(|p| p.objects.iter()).count();
    assert_eq!(pages, 1, "one page number after formatting twice");
}

#[test]
fn formatting_a_report_is_one_undo_step() {
    let mut s = Session::new(messy());
    let before = s.doc.clone();
    s.run("report.format", &json!({})).unwrap();
    assert_ne!(s.doc, before);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}

#[test]
fn the_exported_docx_names_the_report_font_for_thai_text() {
    let mut s = Session::new(messy());
    s.run("report.format", &json!({})).unwrap();
    let bytes = crate::io::save_bytes("report.docx", &s.doc).unwrap();
    let styles = String::from_utf8(
        craft_zip::Archive::open(&bytes, craft_zip::Limits { max_entries: 10_000, max_total_bytes: 64 << 20 })
            .unwrap()
            .read("word/styles.xml", 16 << 20)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert!(styles.contains("TH Sarabun New"), "the report font is in the styles");
    assert!(styles.contains(r#"w:cs="TH Sarabun New""#), "named for complex scripts too, which is what Thai uses");
    assert!(styles.contains("w:szCs"), "Thai has its own size");
}

#[test]
fn typed_text_becomes_a_formatted_report_in_one_undo_step() {
    let mut s = Session::new(Document::new());
    let before = s.doc.clone();
    let text = "บทที่ 1\nบทนำ\n\n1.1 ความเป็นมา\nโครงงานนี้พัฒนาโปรแกรมจัดเอกสาร\n\n\n1.2 วัตถุประสงค์\nเพื่อจัดรูปแบบเอกสารอัตโนมัติ";
    let r = s.run("report.fromText", &json!({"text": text})).unwrap();
    assert_eq!(r["headings"], 3, "บทที่ 1, 1.1 and 1.2: {r}");
    let styles: Vec<_> = paragraphs(&s.doc).into_iter().filter_map(|(_, st)| st).collect();
    assert_eq!(styles, ["Heading1", "Heading2", "Heading2"]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}
