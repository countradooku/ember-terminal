use super::*;
use alacritty_terminal::vte::ansi::Handler;

impl Ui {
    pub(super) fn open_config(&mut self) -> Result<()> {
        let path = self
            .config_path
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No configuration directory"))?;
        if !path.try_exists()? {
            use std::{io::Write, os::unix::fs::OpenOptionsExt};
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?
            }
            let mut f = std::fs::File::options()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)?;
            f.write_all(b"# Ember settings. Press Ctrl Shift L in Ember to reload.\n")?;
            f.sync_all()?;
        }
        ensure!(path.is_file(), "Expected a regular file");
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(path.canonicalize()?);
        self.launch(cmd);
        Ok(())
    }
    pub(super) fn reload(&mut self) {
        match Settings::load(self.config_path.clone()).and_then(|s| {
            validate_bindings(&s)?;
            Ok(s)
        }) {
            Err(e) => self.alert(format!("Reload failed: {e}")),
            Ok(s) => {
                self.r.invalidate_wallpaper();
                self.configure(s);
                self.alert("Configuration reloaded");
                self.request = Some(Request::Preferences);
            }
        }
    }
    pub(super) fn configure(&mut self, s: Settings) {
        self.shortcuts = Default::default();
        self.s = s;
        self.toggle_opacity = false;
        self.window
            .set_blur(self.s.background_blur && self.s.background_opacity < 100);
        self.r
            .appearance(&self.s.font_features, self.s.background_opacity);
        self.r.configure(
            &self.s.font,
            self.s.font_size,
            self.s.line_height,
            self.s.padding,
        );
        self.theme = ember_settings::active_theme(&self.s, self.scheme);
        for t in &mut self.tabs {
            for p in &mut t.panes {
                p.apply_settings(&self.s, &self.theme)
            }
        }
        self.layout();
    }
    pub(super) fn prompt(&mut self, older: bool) {
        let delta = {
            let t = self.active().term.lock();
            let top = -(t.grid().display_offset() as i32);
            let mut lines = t
                .prompt_lines()
                .filter_map(|(l, c)| (c == b'A').then_some(l.0));
            if older {
                lines.rfind(|l| *l < top)
            } else {
                lines.find(|l| *l > top)
            }
            .map(|n| top - n)
        };
        if let Some(delta) = delta {
            self.active()
                .term
                .lock()
                .scroll_display(Scroll::Delta(delta))
        } else if !older {
            self.active().term.lock().scroll_display(Scroll::Bottom)
        } else {
            self.alert("No earlier OSC 133 prompt")
        }
    }
    pub(super) fn select_output(&mut self, at: Option<Line>) {
        let mut t = self.active().term.lock();
        let mut start = None;
        let mut range = None;
        for (line, code) in t.prompt_lines() {
            match code {
                b'A' => start = None,
                b'C' => start = Some(line),
                b'D' => {
                    if let Some(first) = start.take()
                        && line > first
                        && at.is_none_or(|v| v >= first && v < line)
                    {
                        range = Some((first, line - 1))
                    }
                }
                _ => {}
            }
        }
        if let Some((a, b)) = range {
            let mut sel =
                Selection::new(SelectionType::Simple, Point::new(a, Column(0)), Side::Left);
            sel.update(Point::new(b, t.last_column()), Side::Right);
            t.selection = Some(sel);
            t.scroll_to_point(Point::new(a, Column(0)));
        } else {
            drop(t);
            self.alert("No complete OSC 133 output in history")
        }
    }
    pub(super) fn export(&mut self, action: Action) -> Result<()> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let text = if action == ExportSelection {
            self.active()
                .term
                .lock()
                .selection_to_string()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("No selection"))?
        } else {
            let screen = action == ExportScreen;
            let t = self.active().term.lock();
            let first = if screen {
                Line(-(t.grid().display_offset() as i32))
            } else {
                t.topmost_line()
            };
            let last = if screen {
                first + t.screen_lines() - 1
            } else {
                t.bottommost_line()
            };
            t.bounds_to_string(
                Point::new(first, Column(0)),
                Point::new(last, t.last_column()),
            )
        };
        let path = ember_restore::path(false)?.with_file_name(format!(
            "export-{}.txt",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?
        }
        std::fs::File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)?
            .write_all(text.as_bytes())?;
        self.alert(format!("Saved {}", path.display()));
        Ok(())
    }
    pub(super) fn extra(&mut self, a: Action) {
        match a {
            PreviousPrompt | NextPrompt => self.prompt(a == PreviousPrompt),
            Output => self.select_output(None),
            Page(up) => self.active().term.lock().scroll_display(if up {
                Scroll::PageUp
            } else {
                Scroll::PageDown
            }),
            ScrollSelection => {
                let mut t = self.active().term.lock();
                if let Some(range) = t.selection.as_ref().and_then(|s| s.to_range(&*t)) {
                    t.scroll_to_point(range.start)
                } else {
                    drop(t);
                    self.alert("No selection")
                }
            }
            CopyLink => {
                let (x, y, _) = self.cell_at(self.pointer);
                let offset = self.active().term.lock().grid().display_offset() as i32;
                if self.active().area.contains(self.pointer.0, self.pointer.1)
                    && let Some(link) = self.link(Point::new(Line(y as i32 - offset), Column(x)))
                {
                    self.store(Kind::Clipboard, link)
                } else {
                    self.alert("No web link under pointer")
                }
            }
            Export | ExportScreen | ExportSelection => {
                if let Err(e) = self.export(a) {
                    self.alert(e.to_string())
                }
            }
            Reload => self.reload(),
            ReadOnly => {
                let t = &mut self.tabs[self.tab];
                let p = &mut t.panes[t.current];
                p.read_only = !p.read_only;
                let locked = p.read_only;
                self.held.clear();
                self.alert(if locked {
                    "Pane is read-only"
                } else {
                    "Input enabled"
                })
            }
            Equalize => {
                self.tabs[self.tab].tree.equalize();
                self.layout()
            }
            ResetTerminal => {
                self.active().term.lock().reset_state();
                self.screen.reset_motion()
            }
            CopyTitle => self.store(Kind::Clipboard, self.tabs[self.tab].name().to_owned()),
            CopyPath => {
                if let Some(p) = self.active().cwd() {
                    self.store(Kind::Clipboard, p.display().to_string())
                }
            }
            FindSelection => {
                let text = self.active().term.lock().selection_to_string();
                if let Some(s) = text {
                    self.overlay = Overlay::Find;
                    self.query = regex::escape(&s.chars().take(1024).collect::<String>());
                    self.find(false, false, false);
                }
            }
            Top | Bottom => self.active().term.lock().scroll_display(if a == Top {
                Scroll::Top
            } else {
                Scroll::Bottom
            }),
            PastePrimary => self.paste(Kind::Primary),
            ListTabs => {
                self.menu_name = "Tabs";
                self.menu = self
                    .tabs
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (ToTab(i), format!("{}   {}", i + 1, t.name()), ""))
                    .collect();
                self.overlay = Overlay::Commands
            }
            ToTab(i) => self.switch(i),
            _ => unreachable!(),
        }
    }
}
