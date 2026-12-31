use super::*;
impl Editor {
    fn control_id(&self, item: Hit) -> u64 {
        let local = 1000 + self.page as u64 * 1000;
        match item {
            Hit::Page(i) => 100 + i as u64,
            Hit::Save => 110,
            Hit::Cancel => 111,
            Hit::Reset => 112,
            Hit::Swatch(i) => local + 500 + i as u64,
            Hit::Field(i) => local + 4 * i as u64,
            Hit::Step(i, d) => local + 4 * i as u64 + 1 + u64::from(d > 0),
        }
    }
    pub fn controls(&self) -> impl Iterator<Item = (u64, Rect, String, bool)> + '_ {
        self.targets.iter().filter_map(|&(rect, item)| {
            let field = |i: usize| NAMES[self.page].get(i).copied();
            let label = match item {
                Hit::Page(i) => format!(
                    "{} settings{}",
                    PAGES[i],
                    if self.page == i { ", selected" } else { "" }
                ),
                Hit::Save => "Save".into(),
                Hit::Cancel => "Cancel".into(),
                Hit::Reset => "Restore defaults".into(),
                Hit::Swatch(i) => format!("Palette color {i}"),
                Hit::Field(i) => {
                    let name = field(i)?;
                    let value = if (self.page, i) == (2, 0) && !self.draft.shell.is_empty() {
                        self.draft.shell[0].clone()
                    } else {
                        self.value(i)
                    };
                    format!("{name}, {value}")
                }
                Hit::Step(i, d) => {
                    format!("{} {}", if d > 0 { "Next" } else { "Previous" }, field(i)?)
                }
            };
            Some((
                self.control_id(item),
                rect,
                label,
                matches!(item,Hit::Field(i) if i==self.row),
            ))
        })
    }
    pub fn click_control(&mut self, id: u64) -> Option<Outcome> {
        let hit = self
            .targets
            .iter()
            .find(|(_, item)| self.control_id(*item) == id)?
            .1;
        self.targets.clear();
        Some(self.activate(hit))
    }
}
