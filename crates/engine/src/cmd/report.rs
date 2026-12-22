//! Format Project Report (`report.format`): tidy an untidy document and give it the layout most
//! Thai project reports use. The same command serves both ways in: a .docx someone typed and
//! formatted by hand (with or without tables), and plain text pasted into a blank document.
//!
//! What it does, in order (each step can be turned off in the params):
//! 1. `clean`: empty paragraphs used as spacing go, and the direct formatting that fights the
//!    styles (fonts, sizes, indents, spacing, alignment of body text) is removed, so the styles below
//!    govern. Bold, italic, underline, colour, centred titles, equations, lists and tables stay.
//!    A cover page (centred lines before the first chapter or front-matter title) is left alone,
//!    and so are contents lines. List items keep a hanging indent. Tables keep their shape; a
//!    table under a "ตารางที่" caption with no borders gets them, and its first row repeats.
//! 2. `headings`: "บทที่ 1" is Heading 1 and the chapter title under it Heading 2, "1.2 …" and
//!    "1.2.3 …" are Heading 3, and "ตารางที่ 1.1 …" / "ภาพที่ 1.1 …" captions are Heading 4. Each
//!    chapter and front-matter title starts a new page.
//! 3. `styles`: Normal and the headings take the report preset (TH Sarabun New, 16 pt body,
//!    22 pt chapter titles); body paragraphs are justified with a first-line indent.
//! 4. `page`: A4 with 1 inch margins all round.
//! 5. `numbers`: page numbers at the top right.
//!
//! The preset's numbers follow a sample project report; they are constants here so a school's own
//! rules are a change in one place.

use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::props::{Align, Border, Borders, CharProps, LineSpacing};
use wordcraft_doc::{Block, Cell, Document, InlineObject, Paragraph, PartKind, Table};

use super::sel_result;
use crate::{CmdResult, CommandSpec, Selection, Session, p};
use wordcraft_doc::Pos;

/// The Thai report font: the national font most Thai documents use. A computer without it draws
/// the bundled Sarabun, which looks alike.
const FONT: &str = "TH Sarabun New";
const BODY_SIZE: f32 = 16.0;
/// Heading sizes for levels 1 to 4: chapter number, chapter title, section, table or figure caption.
const HEADING_SIZES: [f32; 4] = [22.0, 22.0, 16.0, 16.0];
/// Space above a heading, points.
const HEADING_BEFORE: [f32; 4] = [0.0, 0.0, 10.0, 6.0];
/// Half an inch: the first line of a body paragraph.
const FIRST_LINE_INDENT: f32 = 36.0;
/// A list item: its text is indented this far, its number hangs back by `LIST_HANG`.
const LIST_INDENT: f32 = 36.0;
const LIST_HANG: f32 = 18.0;
/// The gap above a paragraph that follows a table whose blank spacing lines were removed.
const AFTER_TABLE: f32 = 8.0;
/// Indent of a "1.2.3" subsection under its "1.2" section.
const SUBSECTION_INDENT: f32 = 18.0;
/// A4 in points.
const A4: (f32, f32) = (595.3, 841.9);
/// Margins in points: 1 inch all round.
const MARGIN: f32 = 72.0;

/// Starts of a table or figure caption.
const CAPTIONS: &[&str] = &["ตารางที่", "ภาพที่", "รูปที่", "แผนภาพที่", "แผนภูมิที่", "กราฟที่", "table", "figure"];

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
            r#"{"clean"?: bool (default true: empty spacing paragraphs and direct fonts, indents and spacing go; cover page, contents lines, equations, lists and tables are kept), "headings"?: bool (default true: "บทที่ 1" Heading 1, the chapter title Heading 2, "1.2 …" Heading 3, "ตารางที่ 1.1 …" captions Heading 4; each chapter starts a new page), "styles"?: bool (default true: Normal and Heading 1-4 take the report preset, TH Sarabun New 16 pt; body paragraphs are justified with a first-line indent), "page"?: bool (default true: A4, 1 inch margins), "numbers"?: bool (default true: page numbers at the top right)} — tidies the document and lays it out as a Thai project report, with or without tables; one undo step"#,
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
        shape_body(&mut s.doc);
    }
    if page {
        apply_page(&mut s.doc);
    }
    // A document that already shows page numbers keeps where it shows them.
    if numbers && !has_page_number(&s.doc) {
        super::insert::add_page_number(s, &json!({"position": "top", "align": "right"}))?;
    }
    let mut r = sel_result(s)?;
    if let Some(o) = r.as_object_mut() {
        o.insert("removedEmptyParagraphs".into(), json!(counts.removed));
        o.insert("headings".into(), json!(counts.headings));
    }
    Ok(r)
}

/// Whether a header or footer already holds a page-number field.
fn has_page_number(doc: &Document) -> bool {
    doc.parts.values().filter(|part| matches!(part.kind, PartKind::Header | PartKind::Footer)).any(|part| {
        part.blocks.iter().filter_map(|b| b.as_para()).flat_map(|p| &p.objects).any(|o| {
            matches!(o, InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. } if instr.split_whitespace().next().is_some_and(|n| n.eq_ignore_ascii_case("PAGE")))
        })
    })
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

/// What a title is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Head {
    /// "บทที่ 1" (with or without the title after it).
    Chapter,
    /// "บทคัดย่อ", "สารบัญ", "บรรณานุกรม" …
    Front,
    /// "1.2 …" (2 parts) or "1.2.3 …" (3 or more).
    Section(usize),
    /// "ตารางที่ 1.1 …", "ภาพที่ 2 …".
    Caption,
}

/// A line of the table of contents or a list of tables: it carries its own page number and its own
/// style, and must not be read as a title.
fn is_toc_like(p: &Paragraph) -> bool {
    let style = p.props.style.as_deref().unwrap_or("").to_lowercase();
    style.starts_with("toc") || style.starts_with("tableof") || style.starts_with("table of") || p.text.contains('\t')
}

/// Whether the paragraph's style is the plain one (or none): only then is it read as body text.
fn is_plain(p: &Paragraph) -> bool {
    matches!(p.props.style.as_deref(), None | Some("Normal"))
}

fn is_heading_style(p: &Paragraph) -> bool {
    p.props.style.as_deref().is_some_and(|s| s.starts_with("Heading"))
}

fn is_thai_digit(c: char) -> bool {
    ('\u{0E50}'..='\u{0E59}').contains(&c)
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || is_thai_digit(c)
}

/// What kind of title a paragraph's text is, if it is one.
fn heading_kind(text: &str) -> Option<Head> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let lower = t.to_lowercase();
    // A caption runs longer than a title: "ตารางที่ 1.1 นิยามตัวแปร…".
    for c in CAPTIONS {
        if let Some(rest) = lower.strip_prefix(c)
            && rest.chars().next().is_some_and(|ch| ch.is_whitespace() || is_digit(ch))
            && t.chars().count() <= 160
        {
            return Some(Head::Caption);
        }
    }
    // Long lines are sentences, not titles.
    if t.chars().count() > 90 {
        return None;
    }
    if t.starts_with("บทที่") && t.chars().nth(5).is_some_and(|c| c.is_whitespace() || is_digit(c)) {
        return Some(Head::Chapter);
    }
    if FRONT_MATTER.iter().any(|f| lower == *f || lower.strip_prefix(f).is_some_and(|rest| rest.trim().is_empty())) {
        return Some(Head::Front);
    }
    // "1.2 Title" and "1.2.3 Title": two or more dotted parts. A single "1." is a list item.
    let number: String = t.chars().take_while(|c| is_digit(*c) || *c == '.').collect();
    let rest = t[number.len()..].trim_start();
    let parts = number.trim_end_matches('.').split('.').filter(|p| !p.is_empty()).count();
    if parts >= 2 && !rest.is_empty() && number.chars().next().is_some_and(|c| c != '.') && !rest.ends_with(['.', ',', ';']) {
        return Some(Head::Section(parts));
    }
    None
}

/// "บทที่ 3" alone, the chapter title being on the next line.
fn is_chapter_number_only(text: &str) -> bool {
    text.trim().strip_prefix("บทที่").is_some_and(|rest| !rest.trim().is_empty() && rest.trim().chars().all(is_digit))
}

/// The line under "บทที่ 3": short, not a sentence, not a list item.
fn is_chapter_title(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.chars().count() <= 80 && !t.ends_with(['.', ',', ';', ':']) && heading_kind(t).is_none() && !is_list_item(t)
}

/// A numbered or bulleted item typed by hand: "1. …", "1) …", "1.text", "ก. …", "• …", "- …".
fn is_list_item(text: &str) -> bool {
    let t = text.trim_start();
    let mut it = t.chars();
    let Some(first) = it.next() else { return false };
    if matches!(first, '•' | '●' | '·' | '▪' | '–' | '-' | '*') {
        return it.next().is_some_and(char::is_whitespace);
    }
    let digits = t.chars().take_while(|c| is_digit(*c)).count();
    if digits == 0 {
        return ('ก'..='ฮ').contains(&first) && matches!(it.next(), Some('.' | ')')) && it.next().is_some_and(char::is_whitespace);
    }
    if digits > 3 {
        return false;
    }
    let mut after = t.chars().skip(digits);
    match after.next() {
        // "1.2" is a section number and "1.5 บาท" a decimal; "1." and "1.text" are list items.
        Some('.') => after.next().is_some_and(|c| !is_digit(c) && c != '.'),
        Some(')') => after.next().is_some(),
        _ => false,
    }
}

/// Where the cover page ends: the index of the first chapter or front-matter title, when the
/// lines before it are mostly centred (a cover). A cover is laid out with blank lines and sizes of
/// its own, so it is left as it is. Zero when there is no cover.
fn cover_end(doc: &Document) -> usize {
    let first = doc
        .body
        .iter()
        .position(|b| b.as_para().is_some_and(|p| !is_toc_like(p) && matches!(heading_kind(&p.text), Some(Head::Chapter | Head::Front))));
    let Some(first) = first else { return 0 };
    let before: Vec<&Paragraph> = doc.body[..first].iter().filter_map(|b| b.as_para()).filter(|p| !is_blank(p)).collect();
    let centred = before.iter().filter(|p| p.props.align == Some(Align::Center)).count();
    if before.len() >= 3 && centred * 2 >= before.len() { first } else { 0 }
}

/// Whether the text of a caption line starts a table caption (a table follows it, not precedes).
fn is_caption(p: &Paragraph) -> bool {
    heading_kind(&p.text) == Some(Head::Caption)
}

fn clean_body(doc: &mut Document, counts: &mut Counts) {
    let cover = cover_end(doc);
    let old = std::mem::take(&mut doc.body);
    let mut out: Vec<Arc<Block>> = Vec::with_capacity(old.len());
    // Whether the previous kept paragraph was a list item (so an indented paragraph after it
    // continues the item), and whether a table has just ended.
    let mut in_list = false;
    let mut after_table = false;
    for (i, b) in old.iter().enumerate() {
        let last = i + 1 == old.len();
        if i < cover {
            out.push(b.clone());
            continue;
        }
        match &**b {
            Block::Table(_) => {
                let captioned = out.last().and_then(|x| x.as_para()).is_some_and(is_caption);
                let mut nb = b.clone();
                if let Block::Table(t) = Arc::make_mut(&mut nb) {
                    clean_table(t, captioned);
                }
                out.push(nb);
                in_list = false;
                after_table = true;
            }
            Block::Para(p) => {
                // The last block stays a paragraph: a document ends with one.
                if is_blank(p) && !last {
                    // Two tables with nothing between them would join into one.
                    let prev_table = out.last().is_some_and(|x| x.as_table().is_some());
                    let next_table = old[i + 1..].iter().find(|x| !x.as_para().is_some_and(is_blank)).is_some_and(|x| x.as_table().is_some());
                    if !(prev_table && next_table) {
                        counts.removed += 1;
                        continue;
                    }
                }
                if is_toc_like(p) {
                    out.push(b.clone());
                    in_list = false;
                    after_table = false;
                    continue;
                }
                let kind = classify(p, in_list);
                let mut nb = b.clone();
                if let Block::Para(np) = Arc::make_mut(&mut nb) {
                    clean_paragraph(np, kind, after_table);
                }
                in_list = matches!(kind, Kind::List | Kind::Continuation);
                after_table = false;
                out.push(nb);
            }
        }
    }
    doc.body = out;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// A title: its style sets everything.
    Heading,
    /// A list item typed by hand.
    List,
    /// A paragraph indented under a list item.
    Continuation,
    /// Body text.
    Body,
    /// A paragraph with a style of its own (a real list, a quote, a caption): only its fonts are unified.
    Styled,
}

fn classify(p: &Paragraph, in_list: bool) -> Kind {
    if is_heading_style(p) || (is_plain(p) && heading_kind(&p.text).is_some()) {
        Kind::Heading
    } else if !is_plain(p) || p.props.numbering.is_some() {
        Kind::Styled
    } else if is_list_item(&p.text) {
        Kind::List
    } else if in_list && p.props.indent_left.unwrap_or(0.0) >= 20.0 {
        Kind::Continuation
    } else {
        Kind::Body
    }
}

/// Direct formatting that overrides the report styles. Emphasis, colour, tabs, equations and the
/// alignment of centred and right-aligned lines (titles, signatures) are kept.
fn clean_paragraph(p: &mut Paragraph, kind: Kind, after_table: bool) {
    if kind != Kind::Styled {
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
        match kind {
            Kind::List | Kind::Continuation => {
                p.props.indent_left = Some(LIST_INDENT);
                p.props.indent_first = Some(if kind == Kind::List { -LIST_HANG } else { 0.0 });
                p.props.align = p.props.align.or(Some(Align::Justify));
            }
            _ => {}
        }
        if after_table && kind != Kind::Heading {
            p.props.space_before = Some(AFTER_TABLE);
        }
    }
    // A paragraph with a style of its own keeps its sizes, like a table's text below.
    let with_size = kind != Kind::Styled;
    for r in &mut p.runs {
        clear_direct_font(&mut r.props, with_size);
    }
    clear_direct_font(&mut p.mark, with_size);
    p.touch();
}

/// A font set by hand goes, and so does its size when `with_size`: a table or a note may be small
/// on purpose. An equation's math font stays.
fn clear_direct_font(c: &mut CharProps, with_size: bool) {
    if c.font.as_deref().is_some_and(|f| f.to_lowercase().contains("math")) {
        return;
    }
    c.font = None;
    c.font_cs = None;
    c.font_ea = None;
    c.font_ea_theme = None;
    if with_size {
        c.size = None;
        c.size_cs = None;
    }
}

/// A table keeps its shape. Its text takes the report font, a table under a caption that has no
/// borders gets thin ones, and that table's first row is centred and repeats on each page.
fn clean_table(t: &mut Table, captioned: bool) {
    if captioned && t.props.style.as_deref().is_none_or(|s| s == "TableNormal") && !t.props.borders.is_some_and(|b| b.any_visible()) {
        t.props.borders = Some(Borders::all(Border::single(0.5)));
    }
    let multi = t.rows.len() > 1;
    for (ri, row) in t.rows.iter_mut().enumerate() {
        let header = captioned && multi && ri == 0;
        if header {
            row.props.header = true;
        }
        for cell in &mut row.cells {
            clean_cell(cell, header);
        }
    }
}

fn clean_cell(cell: &mut Cell, header: bool) {
    for b in &mut cell.blocks {
        match Arc::make_mut(b) {
            Block::Para(p) => {
                for r in &mut p.runs {
                    clear_direct_font(&mut r.props, false);
                }
                clear_direct_font(&mut p.mark, false);
                if header && p.props.align.is_none() {
                    p.props.align = Some(Align::Center);
                }
                p.touch();
            }
            Block::Table(inner) => clean_table(inner, false),
        }
    }
}

/// Whether the blocks just before `idx`, past any blank paragraphs, end with a section break.
fn follows_section_break(doc: &Document, idx: usize) -> bool {
    for b in doc.body[..idx].iter().rev() {
        match b.as_para() {
            Some(q) if q.section.is_some() => return true,
            Some(q) if is_blank(q) => continue,
            _ => return false,
        }
    }
    false
}

fn mark_headings(doc: &mut Document, counts: &mut Counts) {
    let cover = cover_end(doc);
    let mut after_chapter_number = false;
    let mut seen_content = false;
    for idx in 0..doc.body.len() {
        let Some(p) = doc.body[idx].as_para() else {
            after_chapter_number = false;
            seen_content = true;
            continue;
        };
        if is_blank(p) {
            continue;
        }
        let was_content = seen_content || idx > 0 && doc.body[..idx].iter().any(|b| !b.as_para().is_some_and(is_blank));
        seen_content = true;
        let readable = idx >= cover && !is_toc_like(p) && (is_plain(p) || is_heading_style(p));
        let kind = if readable { heading_kind(&p.text) } else { None };
        // The line under "บทที่ 3" is the chapter title.
        let title = readable && after_chapter_number && kind.is_none() && is_chapter_title(&p.text) && !is_list_item(&p.text);
        after_chapter_number = readable && kind == Some(Head::Chapter) && is_chapter_number_only(&p.text);
        let (level, head) = match (kind, title) {
            (Some(Head::Chapter | Head::Front), _) => (1, kind),
            (None, true) => (2, None),
            (Some(Head::Section(_)), _) => (3, kind),
            (Some(Head::Caption), _) => (4, kind),
            _ => continue,
        };
        // A section break just before (with blank lines after it) already starts the new page.
        let prev_section = follows_section_break(doc, idx);
        if let Block::Para(p) = Arc::make_mut(&mut doc.body[idx]) {
            p.props.style = Some(format!("Heading{level}"));
            match head {
                Some(Head::Chapter | Head::Front) | None => {
                    p.props.align = Some(Align::Center);
                    if level == 1 && was_content && !prev_section {
                        p.props.page_break_before = Some(true);
                    }
                }
                Some(Head::Section(n)) if n >= 3 => p.props.indent_left = Some(SUBSECTION_INDENT),
                _ => {}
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
        normal.para.space_before = Some(0.0);
        normal.para.space_after = Some(0.0);
        normal.para.line_spacing = Some(LineSpacing::Multiple(1.0));
    }
    for (i, size) in HEADING_SIZES.into_iter().enumerate() {
        if let Some(h) = sheet.get_mut(&format!("Heading{}", i + 1)) {
            font(&mut h.chr, size);
            let bold = i < 3;
            h.chr.bold = Some(bold);
            h.chr.bold_cs = Some(bold);
            h.chr.italic = None;
            h.chr.color = None;
            h.para.indent_first = Some(0.0);
            h.para.space_before = Some(HEADING_BEFORE[i]);
            h.para.space_after = Some(0.0);
            h.para.keep_next = Some(true);
            h.para.align = Some(if i < 2 { Align::Center } else { Align::Left });
        }
    }
}

/// Body text looks like a report's: justified, with the first line indented. Only paragraphs the
/// clean step left with no alignment or indent of their own take it, so lists, centred lines,
/// equations and contents lines stay as they are.
fn shape_body(doc: &mut Document) {
    let cover = cover_end(doc);
    for (i, b) in doc.body.iter_mut().enumerate() {
        let Some(p) = b.as_para() else { continue };
        let plain_body = i >= cover
            && is_plain(p)
            && !is_toc_like(p)
            && !p.text.trim().is_empty()
            && p.props.numbering.is_none()
            && p.props.align.is_none()
            && p.props.indent_left.is_none()
            && p.props.indent_first.is_none()
            && heading_kind(&p.text).is_none();
        if plain_body && let Block::Para(p) = Arc::make_mut(b) {
            p.props.align = Some(Align::Justify);
            p.props.indent_first = Some(FIRST_LINE_INDENT);
            p.touch();
        }
    }
}

fn apply_page(doc: &mut Document) {
    let set = |sec: &mut wordcraft_doc::SectionProps| {
        sec.page_w = A4.0;
        sec.page_h = A4.1;
        sec.landscape = false;
        sec.margin_left = MARGIN;
        sec.margin_top = MARGIN;
        sec.margin_right = MARGIN;
        sec.margin_bottom = MARGIN;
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
        assert_eq!(heading_kind("บทที่ 1"), Some(Head::Chapter));
        assert_eq!(heading_kind("บทที่ ๒ วิธีดำเนินงาน"), Some(Head::Chapter));
        assert_eq!(heading_kind("บทคัดย่อ"), Some(Head::Front));
        assert_eq!(heading_kind("Abstract"), Some(Head::Front));
        assert_eq!(heading_kind("1.2 วัตถุประสงค์ของโครงงาน"), Some(Head::Section(2)));
        assert_eq!(heading_kind("2.1.3 การเก็บข้อมูล"), Some(Head::Section(3)));
        assert_eq!(heading_kind("ตารางที่ 1.1 นิยามตัวแปรหมวดที่ 1"), Some(Head::Caption));
        assert_eq!(heading_kind("ภาพที่ 2 โครงสร้างระบบ"), Some(Head::Caption));
        // A list item, a number, and a sentence that starts with a section-like number.
        assert_eq!(heading_kind("1. เปิดโปรแกรม"), None);
        assert_eq!(heading_kind("3.5"), None);
        assert_eq!(heading_kind("2.5 บาทต่อชิ้น ซึ่งเป็นราคาที่ตกลงกันไว้ในสัญญา."), None);
        assert_eq!(heading_kind("บทที่ปรึกษาได้ให้คำแนะนำ"), None);
        assert_eq!(heading_kind("ตารางที่ใช้ในการศึกษานี้แสดงผลลัพธ์"), None);
    }

    #[test]
    fn list_items_are_told_from_section_titles_and_decimals() {
        assert!(is_list_item("1. เพื่อศึกษา"));
        assert!(is_list_item("2.สามารถบอกได้"));
        assert!(is_list_item("3) ข้อสาม"));
        assert!(is_list_item("๔. ข้อสี่"));
        assert!(is_list_item("ก. ข้อแรก"));
        assert!(is_list_item("• จุดแรก"));
        assert!(!is_list_item("1.2 วัตถุประสงค์"));
        assert!(!is_list_item("1.5 บาทต่อชิ้น"));
        assert!(!is_list_item("2569 เป็นปีที่"));
        assert!(!is_list_item("โครงงานนี้"));
    }
}
