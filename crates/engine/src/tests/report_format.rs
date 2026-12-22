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
    assert_eq!(style_of("บทนำ").as_deref(), Some("Heading2"), "the line under the chapter number is the chapter title");
    assert_eq!(style_of("1.1 ความเป็นมา").as_deref(), Some("Heading3"));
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
    // A4, with the same margin on every side.
    let page = &s.doc.last_section;
    assert!((page.page_w - 595.3).abs() < 1.0 && (page.page_h - 841.9).abs() < 1.0);
    assert!(page.margin_left == page.margin_right && page.margin_top == page.margin_bottom && page.margin_left == page.margin_top);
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
    assert_eq!(r["headings"], 4, "บทที่ 1, its title, 1.1 and 1.2: {r}");
    let styles: Vec<_> = paragraphs(&s.doc).into_iter().filter_map(|(_, st)| st).collect();
    assert_eq!(styles, ["Heading1", "Heading2", "Heading3", "Heading3"]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}

fn text_para(text: &str) -> Block {
    Block::Para(wordcraft_doc::Paragraph::with_text(text, Default::default()))
}

fn centred(text: &str) -> Block {
    let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
    p.props.align = Some(wordcraft_doc::props::Align::Center);
    Block::Para(p)
}

fn styled(text: &str, style: &str) -> Block {
    let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
    p.props.style = Some(style.into());
    Block::Para(p)
}

fn table_of(rows: &[&[&str]]) -> Block {
    let mut t = wordcraft_doc::Table::new(rows.len(), rows[0].len(), 400.0);
    t.props.style = None;
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            t.rows[r].cells[c] = wordcraft_doc::Cell::with_text(text);
        }
    }
    Block::Table(t)
}

fn doc_of(blocks: Vec<Block>) -> Document {
    let mut doc = Document::new();
    doc.body = blocks.into_iter().map(Arc::new).collect();
    doc
}

fn para_at<'a>(doc: &'a Document, text: &str) -> &'a wordcraft_doc::Paragraph {
    doc.body.iter().filter_map(|b| b.as_para()).find(|p| p.text == text).unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

#[test]
fn a_cover_page_keeps_its_blank_lines_and_sizes() {
    let mut big = wordcraft_doc::Paragraph::with_text("โครงงานคณิตศาสตร์", Default::default());
    big.props.align = Some(wordcraft_doc::props::Align::Center);
    big.format(0, big.text.len(), &|c| c.size = Some(22.0)).unwrap();
    let doc = doc_of(vec![
        Block::Para(big),
        centred(""),
        centred("คณะผู้จัดทำ"),
        centred(""),
        centred("นายสมชาย ใจดี"),
        centred(""),
        text_para("บทคัดย่อ"),
        text_para("โครงงานนี้พัฒนาโปรแกรมจัดเอกสาร"),
    ]);
    let mut s = Session::new(doc);
    s.run("report.format", &json!({})).unwrap();
    let blanks = s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.text.is_empty()).count();
    assert_eq!(blanks, 3, "the cover's spacing lines stay, or the logo and title would collide");
    assert_eq!(para_at(&s.doc, "โครงงานคณิตศาสตร์").runs[0].props.size, Some(22.0), "the cover title keeps its size");
    let title = para_at(&s.doc, "บทคัดย่อ");
    assert_eq!(title.props.style.as_deref(), Some("Heading1"));
    assert_eq!(title.props.page_break_before, Some(true), "the abstract starts a new page after the cover");
}

#[test]
fn tables_keep_their_shape_and_their_text_is_not_indented() {
    let doc = doc_of(vec![
        text_para("บทที่ 1"),
        text_para("ตารางที่ 1.1 นิยามตัวแปร"),
        table_of(&[&["สัญลักษณ์", "ความหมาย"], &["Cp", "เงินทุนรวม"]]),
        text_para(""),
        table_of(&[&["ก", "ข"], &["ค", "ง"]]),
        text_para(""),
        text_para("ตารางข้างต้นแสดงนิยามของตัวแปรที่ใช้ในแบบจำลอง"),
    ]);
    let mut s = Session::new(doc);
    s.run("report.format", &json!({})).unwrap();
    let tables: Vec<_> = s.doc.body.iter().filter_map(|b| b.as_table()).collect();
    assert_eq!(tables.len(), 2);
    let blocks_between = s.doc.body.iter().position(|b| b.as_table().is_some()).unwrap();
    assert!(s.doc.body[blocks_between + 1].as_table().is_none(), "two tables never touch, or they would join");
    let t = tables[0];
    assert!(t.props.borders.is_some_and(|b| b.any_visible()), "a captioned table with no borders gets them");
    assert!(t.rows[0].props.header, "its header row repeats on each page");
    let cell_para = |r: usize, c: usize| t.rows[r].cells[c].blocks[0].as_para().unwrap().clone();
    assert_eq!(cell_para(0, 0).props.align, Some(wordcraft_doc::props::Align::Center), "header cells are centred");
    assert!(cell_para(1, 1).props.indent_first.is_none(), "table text takes no first-line indent");
    assert_ne!(cell_para(1, 1).props.align, Some(wordcraft_doc::props::Align::Justify));
    // The paragraph after the tables is body text.
    let after = para_at(&s.doc, "ตารางข้างต้นแสดงนิยามของตัวแปรที่ใช้ในแบบจำลอง");
    assert!(after.props.indent_first.is_some_and(|f| f > 0.0));
    assert_eq!(para_at(&s.doc, "ตารางที่ 1.1 นิยามตัวแปร").props.style.as_deref(), Some("Heading4"));
}

#[test]
fn list_items_hang_and_body_text_is_justified_with_a_first_line_indent() {
    let mut under = wordcraft_doc::Paragraph::with_text("รายละเอียดของข้อแรก", Default::default());
    under.props.indent_left = Some(36.0);
    let doc = doc_of(vec![
        text_para("1.2 วัตถุประสงค์"),
        text_para("1. เพื่อศึกษาและวิเคราะห์"),
        Block::Para(under),
        text_para("2.เพื่อพัฒนาเครื่องมือ"),
        text_para("โครงงานนี้พัฒนาโปรแกรมจัดเอกสารอัตโนมัติ"),
    ]);
    let mut s = Session::new(doc);
    s.run("report.format", &json!({})).unwrap();
    let item = para_at(&s.doc, "1. เพื่อศึกษาและวิเคราะห์");
    assert!(item.props.indent_left.unwrap() > 0.0 && item.props.indent_first.unwrap() < 0.0, "a list item hangs its number");
    assert_eq!(item.props.style, None, "a list item is not a heading");
    assert!(para_at(&s.doc, "2.เพื่อพัฒนาเครื่องมือ").props.indent_first.unwrap() < 0.0, "also without a space after the number");
    let cont = para_at(&s.doc, "รายละเอียดของข้อแรก");
    assert_eq!(cont.props.indent_left, item.props.indent_left, "text under an item lines up with the item's text");
    assert_eq!(cont.props.indent_first, Some(0.0));
    let body = para_at(&s.doc, "โครงงานนี้พัฒนาโปรแกรมจัดเอกสารอัตโนมัติ");
    assert_eq!(body.props.align, Some(wordcraft_doc::props::Align::Justify));
    assert!(body.props.indent_first.unwrap() > 0.0 && body.props.indent_left.is_none());
}

#[test]
fn contents_lines_are_not_read_as_titles() {
    let mut toc = wordcraft_doc::Paragraph::with_text("1.1 ที่มาและความสำคัญ\t3", Default::default());
    toc.props.style = Some("TOC3".into());
    toc.props.indent_left = Some(20.0);
    let doc = doc_of(vec![styled("สารบัญ", "Normal"), Block::Para(toc), text_para("บทที่ 1"), text_para("บทนำ")]);
    let mut s = Session::new(doc);
    s.run("report.format", &json!({})).unwrap();
    let line = para_at(&s.doc, "1.1 ที่มาและความสำคัญ\t3");
    assert_eq!(line.props.style.as_deref(), Some("TOC3"));
    assert_eq!(line.props.indent_left, Some(20.0), "a contents line keeps its own indent");
}

#[test]
fn a_document_that_already_numbers_its_pages_keeps_where_it_does() {
    let mut s = Session::new(doc_of(vec![text_para("บทที่ 1"), text_para("บทนำ")]));
    s.run("insert.pageNumber", &json!({"position": "bottom", "align": "center"})).unwrap();
    s.run("report.format", &json!({})).unwrap();
    assert!(s.doc.last_section.headers.default.is_none(), "no second page number at the top");
    assert!(s.doc.last_section.footers.default.is_some());
}
