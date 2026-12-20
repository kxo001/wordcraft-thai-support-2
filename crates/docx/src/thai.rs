//! Thai text in an exported package: the complex-script formatting Word reads for it.
//!
//! Word formats Thai letters with a run's complex-script properties (`w:rFonts/@w:cs`, `w:szCs`,
//! `w:bCs`, `w:iCs`) and never with the Latin ones. WordCraft draws such text with the Latin
//! values when no complex-script value is set (`ResolvedChar::from`), so a document it makes,
//! whose defaults and styles name only a Latin font and size, looks right in WordCraft but opens
//! in Word with Word's own complex-script font and size (#4197). When a document holds Thai text
//! and its defaults carry no complex-script font or size, the writer gives the defaults and every
//! style the complex-script values WordCraft already draws with, and the default complex-script
//! language `th-TH` (`w:lang/@w:bidi`). A file that came from Word names its own complex-script
//! defaults, so it is written as it was read.

use std::borrow::Cow;

use wordcraft_doc::styles::StyleSheet;
use wordcraft_doc::{Block, Blocks, CharProps, Document};

/// The language of Thai text when nothing else names one.
const THAI_LANG: &str = "th-TH";

/// A Thai letter, vowel sign, tone mark, digit or sign (the Thai block without its unassigned
/// first and last code points).
fn is_thai(c: char) -> bool {
    matches!(u32::from(c), 0x0E01..=0x0E3A | 0x0E3F..=0x0E5B)
}

fn blocks_have_thai(blocks: &Blocks) -> bool {
    blocks.iter().any(|block| match &**block {
        Block::Para(paragraph) => paragraph.text.chars().any(is_thai),
        Block::Table(table) => table.rows.iter().any(|row| row.cells.iter().any(|cell| blocks_have_thai(&cell.blocks))),
    })
}

/// Does any story of `doc` (the body, a header, a footnote, a text box, a table cell) hold Thai?
pub(crate) fn document_has_thai(doc: &Document) -> bool {
    blocks_have_thai(&doc.body) || doc.parts.values().any(|part| blocks_have_thai(&part.blocks))
}

/// Give the complex-script properties of `props` the Latin values they borrow when unset, as
/// `ResolvedChar::from` resolves them. A run marked `w:cs` is bold and italic only by `w:bCs`
/// and `w:iCs`, so those two are left alone there.
fn borrow_latin(props: &mut CharProps) {
    if props.font_cs.is_none() {
        props.font_cs.clone_from(&props.font);
    }
    if props.size_cs.is_none() {
        props.size_cs = props.size;
    }
    if props.cs != Some(true) {
        if props.bold_cs.is_none() {
            props.bold_cs = props.bold;
        }
        if props.italic_cs.is_none() {
            props.italic_cs = props.italic;
        }
    }
}

/// The style sheet to write for `doc`: its own, or a copy with the complex-script values of
/// [the module](self) when the document holds Thai and its defaults have none.
pub(crate) fn styles_for_export(doc: &Document) -> Cow<'_, StyleSheet> {
    let styles = doc.styles.as_ref();
    let defaults_name_complex_script = styles.default_chr.font_cs.is_some() || styles.default_chr.size_cs.is_some();
    if defaults_name_complex_script || !document_has_thai(doc) {
        return Cow::Borrowed(styles);
    }
    let mut sheet = styles.clone();
    borrow_latin(&mut sheet.default_chr);
    if sheet.default_chr.lang_bidi.is_none() {
        sheet.default_chr.lang_bidi = Some(THAI_LANG.to_string());
    }
    for style in &mut sheet.styles {
        borrow_latin(&mut style.chr);
    }
    Cow::Owned(sheet)
}
