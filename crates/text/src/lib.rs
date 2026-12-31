#![forbid(unsafe_code)]
//! Terminal graphemes. A leader occupies one or two columns, and carries
//! at most sixteen additional scalars, including variation selectors.
pub mod field;
use unicode_properties::{EmojiStatus, UnicodeEmoji};
pub use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub const MARKS: usize = 16;
pub const CAPACITY: usize = (MARKS + 2) * 4;

#[inline]
pub fn regional(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

#[inline]
pub fn scalar_width(c: char) -> Option<usize> {
    if regional(c) { Some(2) } else { c.width() }
}

// Hot-path ranges which cannot continue a visible base. Ambiguous symbols,
// marks, syllabic blocks and conjoining scripts go through the boundary check.
#[inline]
pub fn candidate(c: char) -> bool {
    !matches!(c, '\0'..='\u{2ff}' | '\u{370}'..='\u{482}' |
        '\u{27c0}'..='\u{27ff}' | '\u{3400}'..='\u{9fff}' | '\u{20000}'..='\u{323af}')
}

pub fn cluster_width(text: &str) -> usize {
    if text.chars().next().is_some_and(regional) {
        2
    } else {
        text.width().min(2)
    }
}

/// Encode locally, including the next scalar when testing a stream boundary.
pub fn encode<'a>(
    buf: &'a mut [u8; CAPACITY],
    first: char,
    rest: &[char],
    next: Option<char>,
) -> &'a str {
    let mut n = first.encode_utf8(buf).len();
    for c in rest.iter().copied().take(MARKS).chain(next) {
        n += c.encode_utf8(&mut buf[n..]).len()
    }
    std::str::from_utf8(&buf[..n]).expect("UTF-8 encoded scalars")
}

pub fn joined_width(first: char, rest: &[char], next: char) -> Option<usize> {
    let mut bytes = [0; CAPACITY];
    let text = encode(&mut bytes, first, rest, Some(next));
    if text.graphemes(true).nth(1).is_some() {
        return None;
    }
    Some(cluster_width(text).max(1))
}

/// Prefer a color face for emoji presentation, while leaving text symbols,
/// digits and characters explicitly requesting VS15 in the normal font.
pub fn emoji(text: &str) -> bool {
    let Some(c) = text.chars().next() else {
        return false;
    };
    if text.contains('\u{fe0e}') || (c.is_ascii() && text.len() == 1) {
        return false;
    }
    if text.contains(['\u{fe0f}', '\u{20e3}']) {
        return c.is_emoji_char();
    }
    matches!(
        c.emoji_status(),
        EmojiStatus::EmojiPresentation
            | EmojiStatus::EmojiPresentationAndModifierBase
            | EmojiStatus::EmojiPresentationAndEmojiComponent
            | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent
    ) || (c.is_emoji_char() && text.chars().any(|c| matches!(c, '\u{1f3fb}'..='\u{1f3ff}')))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn math_and_supplemental_arrows_start_new_clusters() {
        // Some Supplemental Arrows-B can participate in emoji ZWJ sequences.
        assert!(candidate('⤴'));
        assert!(joined_width('🤝', &['\u{200d}'], '⤴').is_some());
        for c in '\u{27c0}'..='\u{27ff}' {
            assert!(!candidate(c));
            assert_eq!(c.width(), Some(1));
            for prefix in [" ", "x", "क्", "🤝\u{200d}", "ᄀ", "🇷"] {
                let text = format!("{prefix}{c}");
                assert_eq!(text.graphemes(true).next_back().unwrap(), c.to_string());
            }
        }
    }

    #[test]
    fn presentation_and_width() {
        for s in ["1️⃣", "🌏", "🇷", "🇷🇴", "🤝🏿", "👨‍👩‍👦", "☕", "❤️"]
        {
            assert!(emoji(s), "{s}");
            assert_eq!(cluster_width(s), 2, "{s}");
        }
        for s in ["❤", "☕︎", "1", "a️", "→", "文", "Ω"] {
            assert!(!emoji(s), "{s}");
        }
        assert_eq!(cluster_width("☕︎"), 1);
        assert_eq!(cluster_width("क्षि"), 2);
    }
    #[test]
    fn clustering_preserves_boundaries() {
        assert_eq!(joined_width('ᄀ', &[], 'ᄁ'), Some(2));
        assert_eq!(joined_width('🇷', &['🇴'], '🇯'), None);
        assert_eq!(joined_width('a', &['\u{200d}'], 'b'), None);
        assert_eq!(joined_width('क', &['्'], 'ष'), Some(2));
        assert_eq!(
            encode(&mut [0; CAPACITY], '🌏', &['🌏'; 64], Some('🌏')).len(),
            CAPACITY
        );
    }
}
