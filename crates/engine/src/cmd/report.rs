//! Format Project Report (`report.format`): tidy an untidy document and give it the layout most
//! Thai project reports use. The same command serves both ways in: a .docx someone typed and
//! formatted by hand, and plain text pasted into a blank document.
//!
//! What it does, in order (each step can be turned off in the params):
//! 1. `clean`: empty paragraphs used as spacing go, and the direct formatting that fights the
//!    styles (fonts, sizes, indents, spacing, alignment of body text) is removed, so the styles
//!    below govern. Bold, italic, underline, colour, centred titles, lists and tables stay.
//! 2. `headings`: chapter and section titles ("บทที่ 1", "1.2 …", "บทคัดย่อ"…) get Heading styles.
//! 3. `styles`: Normal and the headings take the report preset (TH Sarabun New, 16 pt body).
//! 4. `page`: A4 with the wider left and top margins of a bound report.
//! 5. `numbers`: page numbers at the top right.
//!
//! The preset's numbers are the common ones, not one school's rules; they are constants here so a
//! school's own rules are a change in one place.

use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::props::{Align, CharProps, LineSpacing, ParaProps};
use wordcraft_doc::{Block, Document, Paragraph};

use super::sel_result;
use crate::{CmdResult, CommandSpec, Selection, Session, p};
use wordcraft_doc::Pos;

/// The Thai report font: the national font most Thai documents use. A computer without it draws
/// the bundled Sarabun, which looks alike.
const FONT: &str = "TH Sarabun New";
const BODY_SIZE: f32 = 16.0;
/// Heading sizes for levels 1 to 3 (chapter, section, subsection).
const HEADING_SIZES: [f32; 3] = [20.0, 18.0, 16.0];
/// Half an inch: the first line of a body paragraph.
const FIRST_LINE_INDENT: f32 = 36.0;
/// A4 in points.
const A4: (f32, f32) = (595.3, 841.9);
/// Bound-report margins in points: 1.5 in left and top, 1 in right and bottom.
const MARGIN_LEFT: f32 = 108.0;
const MARGIN_TOP: f32 = 108.0;
const MARGIN_RIGHT: f32 = 72.0;
const MARGIN_BOTTOM: f32 = 72.0;

/// Titles that stand alone, unnumbered, as a chapter-level heading.
const FRONT_MATTER: &[&str] = &[
    "บทคัดย่อ",
    "กิตติกรรมประกาศ",
    "สารบัญ",
    "สารบัญตาราง",
    "สารบัญภาพ",
    "บรรณานุกรม",
    "เอกสารอ้างอิง",
    "ภาคผนวก",
    "ประวัติผู้เขียน",
    "abstract",
    "acknowledgements",
    "references",
    "bibliography",
];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("report.format", "Format Project Report", "Layout › Page Setup", format).params(
            r#"{"clean"?: bool (default true: empty spacing paragraphs and direct fonts, sizes, indents and spacing go), "headings"?: bool (default true: "บทที่ 1", "1.2 …", "บทคัดย่อ" … become Heading styles), "styles"?: bool (default true: Normal and Heading 1-3 take the report preset, TH Sarabun New 16 pt), "page"?: bool (default true: A4, margins 1.5 in left and top, 1 in right and bottom), "numbers"?: bool (default true: page numbers at the top right)} — tidies the document and lays it out as a Thai project report; one undo step"#,
        ),
        CommandSpec::new("report.fromText", "Create Report From Text", "Layout › Page Setup", from_text).params(
            r#"{"text": string (the report as typed or pasted: a line break ends a paragraph), plus the params of report.format} — replaces the document's body with the text, then formats it as a Thai project report; one undo step"#,
        ),
    ]
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(true)
}

fn format(s: &mut Session, v: &Value) -> CmdResult {
    let (clean, headings, styles, page, numbers) = (flag(v, "clean"), flag(v, "headings"), flag(v, "styles"), flag(v, "page"), flag(v, "numbers"));
    let mut counts = Counts::default();
    if clean {
        clean_body(&mut s.doc, &mut counts);
    }
    if headings {
        mark_headings(&mut s.doc, &mut counts);
    }
    if styles {
        apply_styles(&mut s.doc);
    }
    if page {
        apply_page(&mut s.doc);
    }
    if numbers {
        super::insert::add_page_number(s, &json!({"position": "top", "align": "right"}))?;
    }
    let mut r = sel_result(s)?;
    if let Some(o) = r.as_object_mut() {
        o.insert("removedEmptyParagraphs".into(), json!(counts.removed));
        o.insert("headings".into(), json!(counts.headings));
    }
    Ok(r)
}

/// `report.fromText`: the pasted text replaces the body, then it is formatted like any other.
fn from_text(s: &mut Session, v: &Value) -> CmdResult {
    let text = p::req_str(v, "text")?;
    s.doc.body = Document::from_text(text).body;
    s.sel = Selection::caret(Pos::body(0, 0));
    format(s, v)
}

#[derive(Default)]
struct Counts {
    removed: usize,
    headings: usize,
}

/// A paragraph that holds nothing: no text, no object, and no section break or page break to keep.
fn is_blank(p: &Paragraph) -> bool {
    p.text.trim().is_empty() && p.objects.is_empty() && p.section.is_none() && p.props.page_break_before != Some(true) && p.props.numbering.is_none()
}

fn clean_body(doc: &mut Document, counts: &mut Counts) {
    let before = doc.body.len();
    // Keep the last block a paragraph: a document ends with one.
    let last = doc.body.len().saturating_sub(1);
    let mut i = 0;
    doc.body.retain(|b| {
        let keep = i == last || !b.as_para().is_some_and(is_blank);
        i += 1;
        keep
    });
    counts.removed = before - doc.body.len();
    for b in &mut doc.body {
        if let Block::Para(p) = Arc::make_mut(b) {
            clean_paragraph(p);
        }
    }
}

/// Direct formatting that overrides the report styles. Emphasis, colour, lists, tabs and the
/// alignment of centred and right-aligned lines (titles, signatures) are kept.
fn clean_paragraph(p: &mut Paragraph) {
    let keep_align = p.props.align.filter(|a| matches!(a, Align::Center | Align::Right));
    p.props.align = keep_align;
    p.props.indent_left = None;
    p.props.indent_right = None;
    p.props.indent_first = None;
    p.props.indent_left_chars = None;
    p.props.indent_right_chars = None;
    p.props.indent_first_chars = None;
    p.props.space_before = None;
    p.props.space_after = None;
    p.props.space_before_lines = None;
    p.props.space_after_lines = None;
    p.props.line_spacing = None;
    for r in &mut p.runs {
        clear_direct_font(&mut r.props);
    }
    clear_direct_font(&mut p.mark);
    p.touch();
}

fn clear_direct_font(c: &mut CharProps) {
    c.font = None;
    c.font_cs = None;
    c.font_ea = None;
    c.font_ea_theme = None;
    c.size = None;
    c.size_cs = None;
}

/// The heading level (1 to 3) of a paragraph's text, if it is a title.
fn heading_level(text: &str) -> Option<u8> {
    let t = text.trim();
    // Long lines are sentences, not titles.
    if t.is_empty() || t.chars().count() > 90 {
        return None;
    }
    if t.starts_with("บทที่") && t.chars().nth(5).is_some_and(|c| c.is_whitespace() || c.is_ascii_digit() || is_thai_digit(c)) {
        return Some(1);
    }
    let lower = t.to_lowercase();
    if FRONT_MATTER.iter().any(|f| lower == *f || lower.strip_prefix(f).is_some_and(|rest| rest.trim().is_empty())) {
        return Some(1);
    }
    // "1.2 Title" and "1.2.3 Title": the number of dotted parts is the level. A single "1." is a
    // list item, not a heading.
    let number: String = t.chars().take_while(|c| c.is_ascii_digit() || is_thai_digit(*c) || *c == '.').collect();
    let rest = t[number.len()..].trim_start();
    let parts = number.trim_end_matches('.').split('.').filter(|p| !p.is_empty()).count();
    if parts >= 2 && !rest.is_empty() && number.chars().next().is_some_and(|c| c != '.') && !rest.ends_with(['.', ',', ';']) {
        return Some(parts.min(3) as u8);
    }
    None
}

fn is_thai_digit(c: char) -> bool {
    ('\u{0E50}'..='\u{0E59}').contains(&c)
}

fn mark_headings(doc: &mut Document, counts: &mut Counts) {
    for b in &mut doc.body {
        let Some(level) = b.as_para().and_then(|p| heading_level(&p.text)) else { continue };
        if let Block::Para(p) = Arc::make_mut(b) {
            p.props.style = Some(format!("Heading{level}"));
            if level == 1 {
                p.props.align = Some(Align::Center);
            }
            p.touch();
            counts.headings += 1;
        }
    }
}

fn apply_styles(doc: &mut Document) {
    let sheet = Arc::make_mut(&mut doc.styles);
    let font = |c: &mut CharProps, size: f32| {
        c.font = Some(FONT.into());
        c.font_cs = Some(FONT.into());
        c.size = Some(size);
        c.size_cs = Some(size);
    };
    font(&mut sheet.default_chr, BODY_SIZE);
    sheet.default_chr.lang_bidi.get_or_insert_with(|| "th-TH".into());
    if let Some(normal) = sheet.get_mut("Normal") {
        font(&mut normal.chr, BODY_SIZE);
        normal.para = ParaProps {
            align: Some(Align::Justify),
            indent_first: Some(FIRST_LINE_INDENT),
            space_before: Some(0.0),
            space_after: Some(0.0),
            line_spacing: Some(LineSpacing::Multiple(1.0)),
            ..normal.para.clone()
        };
    }
    for (i, size) in HEADING_SIZES.into_iter().enumerate() {
        if let Some(h) = sheet.get_mut(&format!("Heading{}", i + 1)) {
            font(&mut h.chr, size);
            h.chr.bold = Some(true);
            h.chr.bold_cs = Some(true);
            h.chr.italic = None;
            h.chr.color = None;
            h.para.indent_first = Some(0.0);
            h.para.space_before = Some(if i == 0 { 0.0 } else { 6.0 });
            h.para.space_after = Some(6.0);
            h.para.align = Some(if i == 0 { Align::Center } else { Align::Left });
        }
    }
}

fn apply_page(doc: &mut Document) {
    let set = |sec: &mut wordcraft_doc::SectionProps| {
        sec.page_w = A4.0;
        sec.page_h = A4.1;
        sec.landscape = false;
        sec.margin_left = MARGIN_LEFT;
        sec.margin_top = MARGIN_TOP;
        sec.margin_right = MARGIN_RIGHT;
        sec.margin_bottom = MARGIN_BOTTOM;
    };
    set(&mut doc.last_section);
    for b in &mut doc.body {
        if b.as_para().is_some_and(|p| p.section.is_some())
            && let Block::Para(p) = Arc::make_mut(b)
            && let Some(sec) = p.section.as_mut()
        {
            set(sec);
            p.touch();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapter_and_section_titles_are_headings_and_sentences_are_not() {
        assert_eq!(heading_level("บทที่ 1"), Some(1));
        assert_eq!(heading_level("บทที่ ๒ วิธีดำเนินงาน"), Some(1));
        assert_eq!(heading_level("บทคัดย่อ"), Some(1));
        assert_eq!(heading_level("Abstract"), Some(1));
        assert_eq!(heading_level("1.2 วัตถุประสงค์ของโครงงาน"), Some(2));
        assert_eq!(heading_level("2.1.3 การเก็บข้อมูล"), Some(3));
        // A list item, a number, and a sentence that starts with a section-like number.
        assert_eq!(heading_level("1. เปิดโปรแกรม"), None);
        assert_eq!(heading_level("3.5"), None);
        assert_eq!(heading_level("2.5 บาทต่อชิ้น ซึ่งเป็นราคาที่ตกลงกันไว้ในสัญญา."), None);
        assert_eq!(heading_level("บทที่ปรึกษาได้ให้คำแนะนำ"), None);
    }
}
