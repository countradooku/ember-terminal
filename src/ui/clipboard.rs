use super::*;
use ember_config::CopyFormat;
use ember_copy::{Contents, Source};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AfterExport {
    Save,
    Copy,
    Paste,
    Open,
}

impl Ui {
    pub(super) fn selected_plain(&self) -> Result<Option<String>> {
        Ok(ember_copy::extract(
            &*self.active().term.lock(),
            &self.theme,
            Source::Selection,
            CopyFormat::Plain,
        )?
        .map(|s| s.plain))
    }
    pub(super) fn copy_selection(
        &mut self,
        format: CopyFormat,
        primary: bool,
        clipboard: bool,
    ) -> bool {
        let result = ember_copy::extract(
            &*self.active().term.lock(),
            &self.theme,
            Source::Selection,
            format,
        );
        let Contents { plain, styled } = match result {
            Ok(Some(data)) if !data.plain.is_empty() => data,
            Ok(_) => return false,
            Err(e) => {
                self.alert(e.to_string());
                return false;
            }
        };
        if !clipboard {
            return self.try_store(Kind::Primary, plain);
        }
        if primary {
            self.store(Kind::Primary, plain.clone())
        }
        match (format, styled) {
            (CopyFormat::Vt, Some(text)) => self.try_store(Kind::Clipboard, text),
            (CopyFormat::Mixed | CopyFormat::Html, Some(html)) => {
                let alt = (format == CopyFormat::Mixed).then_some(plain);
                if self
                    .clipboard()
                    .is_some_and(|c| c.set_html(html, alt).is_ok())
                {
                    true
                } else {
                    self.alert("HTML clipboard unavailable");
                    false
                }
            }
            _ => {
                let ok = self.try_store(Kind::Clipboard, plain);
                if ok && format == CopyFormat::Mixed {
                    self.alert("Copied plain text · formatted selection exceeds 16 MiB")
                }
                ok
            }
        }
    }

    pub(super) fn export(&mut self, action: Action, after: AfterExport) -> Result<()> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let source = match action {
            ExportScreen => Source::Viewport,
            ExportSelection => Source::Selection,
            _ => Source::History,
        };
        let text = ember_copy::extract(
            &*self.active().term.lock(),
            &self.theme,
            source,
            CopyFormat::Plain,
        )?
        .filter(|s| !s.plain.is_empty())
        .ok_or_else(|| anyhow::anyhow!("No text to export"))?
        .plain;
        let path = ember_restore::path(false)?.with_file_name(format!(
            "export-{}.txt",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?
        }
        let mut file = std::fs::File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)?;
        if let Err(e) = file.write_all(text.as_bytes()) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(e.into());
        }
        drop(file);
        match after {
            AfterExport::Save => self.alert(format!("Saved {}", path.display())),
            AfterExport::Copy => {
                if self.try_store(Kind::Clipboard, path.display().to_string()) {
                    self.alert("Copied export path")
                }
            }
            AfterExport::Paste => {
                let filename = path
                    .to_str()
                    .ok_or_else(|| anyhow::anyhow!("Export path is not UTF-8"))?;
                ensure!(
                    !filename.contains(char::is_control),
                    "Unsupported characters in export path"
                );
                let quoted = format!("'{}'", filename.replace('\'', "'\\''"));
                self.send(&input::paste(
                    &quoted,
                    self.active().mode().contains(Mode::BRACKETED_PASTE),
                ))
            }
            AfterExport::Open => {
                let mut cmd = std::process::Command::new("xdg-open");
                cmd.arg(path.canonicalize()?);
                self.launch(cmd)
            }
        }
        Ok(())
    }
}
