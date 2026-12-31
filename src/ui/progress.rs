use super::*;
pub(super) fn draw(r: &mut Renderer, task: Progress, x: i32, y: i32, w: i32, h: i32) {
    if w < 1 {
        return;
    }
    r.rect(x, y, w, h, 0x354153);
    let color = match task.state {
        2 => 0xff7777,
        3 => 0x85bcff,
        4 => 0xffc05c,
        _ => 0x66e4bf,
    };
    if task.state == 3 {
        let width = (w / 4).max(1);
        let ms = task
            .expires
            .saturating_duration_since(Instant::now())
            .as_millis();
        let phase = (ms % 1800) as i32;
        let offset = (w - width) * (phase - 900).abs() / 900;
        r.rect(x + offset, y, width, h, color)
    } else {
        let pixels = if task.value == 0 && matches!(task.state, 2 | 4) {
            w
        } else {
            (i32::from(task.value) * w / 100).max(1)
        };
        r.rect(x, y, pixels, h, color)
    }
}
impl Ui {
    pub(super) fn progress_timer(&mut self, now: Instant, next: &mut Option<Instant>) {
        let mut animate = false;
        let mut redraw = false;
        for pane in self.tabs.iter_mut().flat_map(|t| &mut t.panes) {
            let Some(state) = pane.progress else { continue };
            if state.expires <= now {
                pane.progress = None;
                redraw = true
            } else {
                animate |= state.state == 3;
                *next = Some(next.map_or(state.expires, |n| n.min(state.expires)));
            }
        }
        if animate && !self.hidden && self.editor.is_none() {
            if self.progress_at <= now {
                redraw = true;
                self.progress_at = now + Duration::from_millis(33);
            }
            *next = Some(next.map_or(self.progress_at, |n| n.min(self.progress_at)));
        }
        if redraw {
            self.window.request_redraw()
        }
    }
}
