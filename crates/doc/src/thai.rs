//! Words and line breaks inside Thai text. Thai has no spaces between words, and UAX #14 gives
//! its letters the class SA, "complex context", which it leaves to a dictionary: a line used to
//! break in the middle of a word, or between a vowel written before its consonant and that
//! consonant, and a double-click selected a whole run of words. Word cuts Thai between words.
//! The dictionary segmenter of ICU4X finds those places for line breaking, word selection and
//! Ctrl+arrow movement.

use std::sync::OnceLock;

use icu_segmenter::options::LineBreakOptions;
use icu_segmenter::{LineSegmenter, LineSegmenterBorrowed};

/// A character of the Thai block.
pub fn is_thai(c: char) -> bool {
    matches!(u32::from(c), 0x0E00..=0x0E7F)
}

/// Does `text` hold a Thai character?
pub fn has_thai(text: &str) -> bool {
    text.chars().any(is_thai)
}

/// The segmenter, built on first use: its data is compiled in, so building it only wires the
/// tables up.
fn segmenter() -> &'static LineSegmenterBorrowed<'static> {
    static SEGMENTER: OnceLock<LineSegmenterBorrowed<'static>> = OnceLock::new();
    SEGMENTER.get_or_init(|| LineSegmenter::new_dictionary(LineBreakOptions::default()))
}

/// The byte offsets inside the runs of Thai text in `text` where a line may break: between two
/// words of a run, never at its ends (what stands beside a run, a space or a Latin word, takes
/// its breaks from UAX #14 as before). Sorted.
pub fn breaks(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut run_start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        match (run_start, is_thai(c)) {
            (None, true) => run_start = Some(i),
            (Some(start), false) => {
                run_breaks(text, start, i, &mut found);
                run_start = None;
            }
            _ => {}
        }
    }
    if let Some(start) = run_start {
        run_breaks(text, start, text.len(), &mut found);
    }
    found
}

/// Add the line breaks inside Thai text to `found`, a sorted list of break offsets, keeping it
/// sorted and free of repeats. A text without Thai is left alone.
pub fn add_breaks(text: &str, found: &mut Vec<usize>) {
    if !has_thai(text) {
        return;
    }
    found.extend(breaks(text));
    found.sort_unstable();
    found.dedup();
}

/// The breaks strictly inside `text[start..end]`, a run of Thai, in `found`.
fn run_breaks(text: &str, start: usize, end: usize, found: &mut Vec<usize>) {
    let Some(run) = text.get(start..end) else { return };
    found.extend(segmenter().segment_str(run).filter(|&b| b > 0 && b < run.len()).map(|b| start + b));
}

/// The start and end of the run of Thai that holds the character starting at `at`.
fn run_bounds(text: &str, at: usize) -> Option<(usize, usize)> {
    if !text.get(at..)?.chars().next().is_some_and(is_thai) {
        return None;
    }
    let start = text.get(..at)?.char_indices().rev().take_while(|&(_, c)| is_thai(c)).last().map_or(at, |(i, _)| i);
    let end = text.get(at..)?.char_indices().find(|&(_, c)| !is_thai(c)).map_or(text.len(), |(i, _)| at + i);
    Some((start, end))
}

/// The word boundaries of the run of Thai that holds the character starting at `at`: the start
/// of the run, the breaks between its words, the end of the run. `None` when that character is
/// not Thai. Only that run is segmented, so a key press in a long paragraph stays cheap.
pub fn run_words(text: &str, at: usize) -> Option<Vec<usize>> {
    let (start, end) = run_bounds(text, at)?;
    let mut words = vec![start];
    run_breaks(text, start, end, &mut words);
    words.push(end);
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "การพัฒนาโปรแกรม" (the development of programs): การ | พัฒนา | โปรแกรม.
    const SENTENCE: &str = "การพัฒนาโปรแกรม";

    #[test]
    fn a_run_of_thai_breaks_between_words() {
        let at = breaks(SENTENCE);
        assert!(!at.is_empty(), "a sentence of three words has breaks inside it");
        assert!(at.iter().all(|&i| SENTENCE.is_char_boundary(i)));
    }

    #[test]
    fn a_vowel_written_before_its_consonant_is_never_cut_from_it() {
        // เ แ โ ใ ไ are spoken after the consonant they are written before.
        let text = "การเวิร์ดแล้วโปรแกรมใหม่ไทย";
        for &i in &breaks(text) {
            let before = text.get(..i).and_then(|t| t.chars().next_back()).unwrap_or(' ');
            assert!(!matches!(u32::from(before), 0x0E40..=0x0E44), "break at {i} after {before}");
        }
    }

    #[test]
    fn breaks_stay_inside_the_runs_of_thai() {
        let text = "Word การพัฒนาโปรแกรม 2026";
        let first_thai = text.find('ก').unwrap();
        let last_thai = text.rfind('ม').unwrap() + 'ม'.len_utf8();
        let at = breaks(text);
        assert!(!at.is_empty());
        assert!(at.iter().all(|&i| i > first_thai && i < last_thai), "{at:?} within {first_thai}..{last_thai}");
    }

    #[test]
    fn text_without_thai_has_no_thai_breaks() {
        assert!(breaks("No Thai here, 2026.").is_empty());
        assert!(breaks("").is_empty());
    }

    #[test]
    fn run_words_run_from_the_start_of_the_run_to_its_end() {
        let text = "Word การพัฒนาโปรแกรม 2026";
        let start = text.find('ก').unwrap();
        let end = start + SENTENCE.len();
        let at_middle = start + "การ".len();
        let words = run_words(text, at_middle).unwrap();
        assert_eq!((words.first(), words.last()), (Some(&start), Some(&end)));
        assert!(words.len() > 2);
        assert!(run_words(text, 0).is_none(), "a Latin letter is no run of Thai");
    }
}
