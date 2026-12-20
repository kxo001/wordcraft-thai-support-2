//! Thai wraps between words (#4197). It has no spaces, and UAX #14 leaves its letters to a
//! dictionary, so a line used to break in the middle of a word, or leave a vowel written before
//! its consonant (เ แ โ ใ ไ) at the end of a line. Like the other complex-script wrap tests these
//! don't depend on installed fonts: a missing font draws .notdef boxes, the breaks are the same.

use crate::*;
use wordcraft_doc::StoryRef;

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

/// The lines of body paragraph 0, as (start, stop) byte offsets.
fn lines_of(doc: &Document) -> Vec<(usize, usize)> {
    let l = lay(doc);
    for p in &l.pages {
        for it in &p.items {
            if let Placed::Lines { story: StoryRef::Body, path, para, .. } = it
                && path.0 == vec![0]
            {
                return para.lines.iter().map(|line| (line.start, line.stop)).collect();
            }
        }
    }
    panic!("paragraph 0 not laid out");
}

#[test]
fn thai_lines_start_between_words() {
    crate::test_fonts();
    let text = "การพัฒนาโปรแกรมประมวลผลคำภาษาไทยต้องรองรับการตัดคำและการแสดงผลสระวรรณยุกต์".repeat(4);
    let lines = lines_of(&Document::from_text(&text));
    assert!(lines.len() > 1, "{} lines", lines.len());
    let words = wordcraft_doc::thai::breaks(&text);
    for &(start, _) in lines.iter().skip(1) {
        assert!(words.contains(&start), "a line starts at {start}, inside a word of {text}");
    }
}

#[test]
fn a_vowel_written_before_its_consonant_never_ends_a_line() {
    crate::test_fonts();
    // Long words in a column a few letters wide: a word is longer than a line, so its lines break
    // inside it and only the cluster rules decide where. Several widths put the cut after
    // different letters.
    let text = "เครื่องคอมพิวเตอร์ เสร็จสมบูรณ์ โรงพยาบาล ไปรษณีย์ แผนกต้อนรับ ".repeat(8);
    let mut cut_inside_a_word = 0;
    for margin in [284.0_f32, 286.0, 288.0, 290.0, 292.0, 294.0] {
        let mut doc = Document::from_text(&text);
        doc.last_section.page_w = 612.0;
        doc.last_section.margin_left = margin;
        doc.last_section.margin_right = margin;
        let lines = lines_of(&doc);
        for (n, &(start, stop)) in lines.iter().enumerate() {
            let line = text.get(start..stop).unwrap_or_default();
            let last = line.chars().next_back().unwrap_or(' ');
            assert!(!matches!(u32::from(last), 0x0E40..=0x0E44), "margin {margin}: a line ends with {last}: {line}");
            if n > 0 && !text.get(..start).is_some_and(|t| t.ends_with(' ')) && !wordcraft_doc::thai::breaks(&text).contains(&start) {
                cut_inside_a_word += 1;
            }
        }
    }
    assert!(cut_inside_a_word > 0, "the columns were too wide for a word to be cut");
}
