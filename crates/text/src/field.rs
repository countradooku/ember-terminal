//! Single-line search and title input. The UI edits byte ranges bounded by
//! graphemes. Accessibility offsets count Unicode scalar values.
use super::{UnicodeSegmentation, cluster_width};
use std::ops::{Deref, Range};

#[derive(Default, Debug)]
pub struct Field {
    value: String,
    anchor: usize,
    caret: usize,
}
impl Deref for Field {
    type Target = str;
    fn deref(&self) -> &str {
        &self.value
    }
}
impl From<String> for Field {
    fn from(mut value: String) -> Self {
        if let Some((i, _)) = value.char_indices().nth(4096) {
            value.truncate(i)
        }
        let caret = value.len();
        Self {
            value,
            anchor: caret,
            caret,
        }
    }
}
pub struct View<'a> {
    pub text: &'a str,
    pub start: usize,
    pub selected: Range<usize>,
    pub caret: usize,
}
pub fn width(s: &str) -> usize {
    s.graphemes(true).map(cluster_width).sum()
}

impl Field {
    pub fn clear(&mut self) {
        self.value.clear();
        self.anchor = 0;
        self.caret = 0;
    }
    fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn selection(&self) -> &str {
        &self.value[self.range()]
    }
    pub fn offsets(&self) -> (usize, usize) {
        (
            self.value[..self.anchor].chars().count(),
            self.value[..self.caret].chars().count(),
        )
    }
    pub fn select(&mut self, anchor: usize, focus: usize) -> bool {
        let at = |n| {
            self.char_indices()
                .map(|(i, _)| i)
                .chain([self.len()])
                .nth(n)
        };
        let (Some(a), Some(b)) = (at(anchor), at(focus)) else {
            return false;
        };
        let boundary = |i| i == self.len() || self.grapheme_indices(true).any(|(pos, _)| i == pos);
        if !boundary(a) || !boundary(b) {
            return false;
        }
        self.anchor = a;
        self.caret = b;
        true
    }
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.len();
    }
    pub fn edge(&mut self, end: bool, extend: bool) {
        self.caret = if end { self.len() } else { 0 };
        if !extend {
            self.anchor = self.caret;
        }
    }
    pub fn step(&mut self, right: bool, extend: bool) {
        self.caret = if !extend && self.caret != self.anchor {
            if right {
                self.range().end
            } else {
                self.range().start
            }
        } else if right {
            self.caret
                + self.value[self.caret..]
                    .graphemes(true)
                    .next()
                    .map_or(0, str::len)
        } else {
            self.value[..self.caret]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
        };
        if !extend {
            self.anchor = self.caret;
        }
    }
    pub fn delete(&mut self, right: bool) {
        if self.caret == self.anchor {
            self.step(right, true)
        }
        self.replace("")
    }
    pub fn replace(&mut self, text: &str) {
        let range = self.range();
        let remaining = self.chars().count() - self.selection().chars().count();
        let insert: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(256usize.saturating_sub(remaining))
            .collect();
        if !text.is_empty() && insert.is_empty() {
            return;
        }
        let at = range.start + insert.len();
        self.value.replace_range(range, &insert);
        self.caret = self
            .grapheme_indices(true)
            .find(|(i, _)| *i >= at)
            .map_or(self.len(), |(i, _)| i);
        self.anchor = self.caret;
    }
    pub fn view(&self, columns: usize) -> View<'_> {
        let mut start = self.caret;
        let mut caret = 0;
        for (i, c) in self[..self.caret].grapheme_indices(true).rev() {
            let w = cluster_width(c);
            if caret + w >= columns {
                break;
            }
            caret += w;
            start = i;
        }
        let range = self.range();
        let col = |pos: usize| width(&self[start..pos.max(start)]).min(columns);
        View {
            text: &self[start..],
            start: width(&self[..start]),
            selected: col(range.start)..col(range.end),
            caret,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_clusters_and_selection() {
        let mut q = Field::from("a👩🏾‍💻e\u{301}漢".to_owned());
        q.step(false, false);
        q.delete(false);
        assert_eq!(&*q, "a👩🏾‍💻漢");
        assert!(!q.select(2, 2));
        assert!(q.select(5, 1));
        assert_eq!(q.selection(), "👩🏾‍💻");
        q.replace("猫");
        assert_eq!(q.offsets(), (2, 2));
        let v = q.view(3);
        assert_eq!((v.text, v.caret, v.start), ("猫漢", 2, 1));
        q.delete(true);
        assert_eq!(&*q, "a猫");
        q.select_all();
        q.replace("\t\nHello");
        assert_eq!(&*q, "Hello");
    }
    #[test]
    fn bounded_edits_keep_suffix() {
        let mut q = Field::from("x".repeat(256));
        q.edge(false, false);
        q.step(true, true);
        q.replace("yz");
        assert_eq!(q.len(), 256);
        assert!(q.starts_with("yx"));
        assert!(!q.select(0, usize::MAX));
    }
}
