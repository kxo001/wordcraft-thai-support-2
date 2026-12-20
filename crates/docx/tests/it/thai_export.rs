//! Thai text in a written package (#4197). Word draws Thai with a run's complex-script font, size,
//! bold and italic, which WordCraft borrows from the Latin ones while it draws. A document whose
//! defaults and styles name only a Latin font and size therefore opened in Word with Word's own
//! complex-script font and size. The writer gives such a document, when it holds Thai, the
//! complex-script values WordCraft draws with, and leaves every other document as it was.

use std::sync::Arc;

use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Document, Paragraph, para_block};

const THAI: &str = "การพัฒนาโปรแกรมประมวลผลคำภาษาไทย ที่ ปู่ น้ำ";

/// A part of a written package, as text.
fn part(bytes: &[u8], name: &str) -> String {
    let mut z = craft_zip::Archive::open(bytes, craft_zip::Limits { max_entries: 10_000, max_total_bytes: 64 << 20 }).unwrap();
    String::from_utf8(z.read(name, 16 << 20).unwrap().unwrap()).unwrap()
}

/// The `w:rPr` of the document defaults in `styles.xml`.
fn default_rpr(styles: &str) -> &str {
    styles.split("<w:rPrDefault>").nth(1).and_then(|s| s.split("</w:rPrDefault>").next()).unwrap()
}

/// The `w:rPr` of the style `id` in `styles.xml`.
fn style_rpr<'a>(styles: &'a str, id: &str) -> &'a str {
    let style = styles.split(&format!(r#"w:styleId="{id}""#)).nth(1).and_then(|s| s.split("</w:style>").next()).unwrap();
    style.split("<w:rPr>").nth(1).and_then(|s| s.split("</w:rPr>").next()).unwrap_or_default()
}

/// The value of the attribute `name` in `xml`; `tag` narrows it to the element that opens with it
/// (`<w:sz w:val` is the `w:val` of `w:sz`), so `w:szCs` is not mistaken for `w:sz`.
fn attr<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    xml.split(&format!(r#"{name}=""#)).nth(1).and_then(|s| s.split('"').next())
}

/// The `w:val` of the run property `tag` (`w:sz`, `w:szCs`) in `rpr`.
fn val<'a>(rpr: &'a str, tag: &str) -> Option<&'a str> {
    attr(rpr, &format!("<{tag} w:val"))
}

fn doc_of(text: &str) -> Document {
    let mut d = Document::new();
    d.body = vec![para_block(Paragraph::with_text(text, CharProps::default()))];
    d
}

fn styles_of(d: &Document) -> String {
    part(&wordcraft_docx::write(d).unwrap(), "word/styles.xml")
}

/// A style that is bold and sized in the Latin properties only.
fn make_heading_bold(d: &mut Document) {
    let sheet = Arc::make_mut(&mut d.styles);
    let heading = sheet.styles.iter_mut().find(|s| s.id == "Heading1").unwrap();
    heading.chr.bold = Some(true);
    heading.chr.size = Some(20.0);
    heading.chr.font_cs = None;
    heading.chr.size_cs = None;
    heading.chr.bold_cs = None;
}

#[test]
fn thai_text_gets_the_complex_script_defaults_that_word_reads() {
    let styles = styles_of(&doc_of(THAI));
    let rpr = default_rpr(&styles);
    let latin = attr(rpr, "w:ascii").unwrap();
    assert_eq!(attr(rpr, "w:cs"), Some(latin), "the complex-script font is the Latin one: {rpr}");
    assert_eq!(val(rpr, "w:szCs"), val(rpr, "w:sz"), "the complex-script size is the Latin one: {rpr}");
    assert!(val(rpr, "w:sz").is_some(), "{rpr}");
    assert_eq!(attr(rpr, "w:bidi"), Some("th-TH"), "Thai is the complex-script language: {rpr}");
}

#[test]
fn a_style_gets_the_complex_script_bold_and_size_of_its_latin_ones() {
    let mut d = doc_of(THAI);
    make_heading_bold(&mut d);
    let styles = styles_of(&d);
    let rpr = style_rpr(&styles, "Heading1");
    assert!(rpr.contains("<w:b/>") && rpr.contains("<w:bCs/>"), "bold and complex-script bold together: {rpr}");
    assert!(rpr.contains(r#"<w:sz w:val="40"/>"#) && rpr.contains(r#"<w:szCs w:val="40"/>"#), "size and complex-script size together: {rpr}");
}

#[test]
fn a_document_without_thai_is_written_as_before() {
    let mut d = doc_of("Plain Latin text");
    make_heading_bold(&mut d);
    let styles = styles_of(&d);
    let defaults = default_rpr(&styles);
    assert!(!defaults.contains("w:szCs") && !defaults.contains("w:bidi") && attr(defaults, "w:cs").is_none(), "{defaults}");
    let rpr = style_rpr(&styles, "Heading1");
    assert!(!rpr.contains("<w:bCs/>") && !rpr.contains("w:szCs"), "{rpr}");
}

#[test]
fn defaults_that_name_a_complex_script_font_are_kept() {
    // What a file from Word carries: the author chose the complex-script font and size.
    let mut d = doc_of(THAI);
    make_heading_bold(&mut d);
    let sheet = Arc::make_mut(&mut d.styles);
    sheet.default_chr.font_cs = Some("Cordia New".into());
    sheet.default_chr.size_cs = Some(14.0);
    let styles = styles_of(&d);
    let defaults = default_rpr(&styles);
    assert_eq!(attr(defaults, "w:cs"), Some("Cordia New"));
    assert_eq!(val(defaults, "w:szCs"), Some("28"), "{defaults}");
    assert_eq!(attr(defaults, "w:bidi"), None, "no language was added to a file that named its own: {defaults}");
    let rpr = style_rpr(&styles, "Heading1");
    assert!(!rpr.contains("<w:bCs/>") && !rpr.contains("w:szCs"), "a style inherits the author's complex-script values: {rpr}");
}

#[test]
fn thai_in_a_table_cell_counts() {
    let mut d = doc_of("Latin");
    let mut table = wordcraft_doc::Table::new(1, 1, 200.0);
    if let Some(cell) = table.rows.first_mut().and_then(|r| r.cells.first_mut()) {
        *cell = wordcraft_doc::table::Cell::with_text(THAI);
    }
    d.body.push(Arc::new(wordcraft_doc::Block::Table(table)));
    let styles = styles_of(&d);
    assert_eq!(attr(default_rpr(&styles), "w:bidi"), Some("th-TH"));
}
