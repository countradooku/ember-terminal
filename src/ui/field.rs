use super::*;
use ember_text::field::{Field, width};

impl Ui {
    pub(super) fn field_key(&mut self, key: &Key<&str>) -> bool {
        let shift = self.mods.shift_key();
        let ctrl = platform::primary(self.mods);
        let overview = self.overlay == Overlay::Overview;
        match key {
            Key::Named(N::Backspace | N::Delete) => {
                self.query.delete(*key == Key::Named(N::Delete));
                self.edit("");
            }
            Key::Named(N::Home | N::End) if !overview || shift || ctrl => {
                self.query.edge(*key == Key::Named(N::End), shift)
            }
            Key::Named(N::ArrowLeft | N::ArrowRight) if !overview || shift || ctrl => {
                self.query.step(*key == Key::Named(N::ArrowRight), shift)
            }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("a") => self.query.select_all(),
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("v") => self.paste(Kind::Clipboard),
            Key::Character(c)
                if ctrl
                    && !self.query.selection().is_empty()
                    && (c.eq_ignore_ascii_case("x") || c.eq_ignore_ascii_case("c")) =>
            {
                if self.try_store(Kind::Clipboard, self.query.selection().to_owned())
                    && c.eq_ignore_ascii_case("x")
                {
                    self.edit("")
                }
            }
            _ => return false,
        }
        self.window.request_redraw();
        true
    }
}

pub(super) fn draw(r: &mut Renderer, field: &Field, preedit: &str, x: i32, y: i32, right: i32) {
    let cw = r.cw.max(1);
    let columns = ((right - x) / cw).max(0) as usize;
    if columns == 0 {
        return;
    }
    let view = field.view(columns.saturating_sub(width(preedit)));
    if !view.selected.is_empty() {
        r.rect(
            x + view.selected.start as i32 * cw,
            y,
            view.selected.len() as i32 * cw,
            r.ch,
            0x40516b,
        )
    }
    let caret = x + view.caret as i32 * cw;
    if preedit.is_empty() {
        r.text(x, y, view.text, TEXT, right, false);
        r.rect(caret, y, 2, r.ch, TEXT)
    } else {
        let (_, pos) = field.offsets();
        let at = field
            .char_indices()
            .nth(pos)
            .map_or(field.len(), |(i, _)| i);
        let before = &view.text[..at - (field.len() - view.text.len())];
        r.text(x, y, before, TEXT, caret, false);
        r.text(caret, y, preedit, 0xffb478, right, false);
        let end = caret + width(preedit) as i32 * cw;
        if end < right {
            r.text(end, y, &field[at..], TEXT, right, false);
            r.rect(end, y, 2, r.ch, TEXT)
        }
    }
}
