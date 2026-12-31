#![forbid(unsafe_code)]
//! A workspace stores geometry and working directories. No executable fields.
use anyhow::{Context, Result, ensure};
use hioke_layout::Split;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowState>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub window_label: String,
    pub version: u8,
    pub active: usize,
    pub tabs: Vec<SavedTab>,
}
/// Size is the normal (unmaximized) client area in logical pixels.
/// The optional X11 outer position is in physical desktop coordinates.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct WindowState {
    pub size: [u32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[i32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    pub maximized: bool,
    pub fullscreen: bool,
}
impl WindowState {
    pub fn visible_on(&self, x: i32, y: i32, w: u32, h: u32) -> bool {
        self.position.is_some_and(|[left, top]| {
            let dx = i64::from(left) - i64::from(x);
            let dy = i64::from(top) - i64::from(y);
            dx >= 0 && dy >= 0 && dx + 80 <= i64::from(w) && dy + 40 <= i64::from(h)
        })
    }
}
#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct SavedTab {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pane_labels: Vec<String>,
    pub current: usize,
    pub label: String,
    pub zoom: bool,
    pub dirs: Vec<String>,
    // Prefix order. Leaves are pane indices. A negative number encodes the axis and ratio.
    pub layout: Vec<i32>,
}
pub fn encode(tree: &Split, ids: &[u64]) -> Vec<i32> {
    fn visit(tree: &Split, ids: &[u64], out: &mut Vec<i32>) {
        match tree {
            Split::Leaf(id) => {
                out.push(ids.iter().position(|v| v == id).unwrap_or(ids.len()) as i32)
            }
            Split::Pair { a, b, rows, ratio } => {
                out.push(-((ratio * 100000.).round() as i32) * 2 - i32::from(*rows));
                visit(a, ids, out);
                visit(b, ids, out)
            }
        }
    }
    let mut out = Vec::new();
    visit(tree, ids, &mut out);
    out
}
impl SavedTab {
    pub fn tree(&self, ids: &[u64]) -> Result<Split> {
        ensure!(
            !ids.is_empty() && ids.len() <= 64 && self.layout.len() == 2 * ids.len() - 1,
            "bad layout length"
        );
        let mut stack = Vec::new();
        let mut seen = [false; 64];
        for &v in self.layout.iter().rev() {
            if v >= 0 {
                let i = v as usize;
                ensure!(i < ids.len() && !seen[i], "invalid pane index");
                seen[i] = true;
                stack.push(Split::Leaf(ids[i]))
            } else {
                let code = v.unsigned_abs();
                let ratio = (code / 2) as f32 / 100000.;
                ensure!((0.1..=0.9).contains(&ratio), "invalid split ratio");
                let pair = {
                    let a = Box::new(stack.pop().context("missing left split")?);
                    let b = Box::new(stack.pop().context("missing right split")?);
                    Split::Pair {
                        a,
                        b,
                        rows: code % 2 == 1,
                        ratio,
                    }
                };
                stack.push(pair)
            }
        }
        ensure!(
            stack.len() == 1 && seen[..ids.len()].iter().all(|v| *v),
            "invalid split tree"
        );
        Ok(stack.pop().unwrap())
    }
}
const LIMIT: u64 = 512 * 1024;
fn valid_label(text: &str) -> bool {
    text.len() <= 4096 && !text.contains(char::is_control)
}
impl Workspace {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1
                && valid_label(&self.window_label)
                && self.active < self.tabs.len()
                && self.tabs.iter().map(|t| t.dirs.len()).sum::<usize>() <= 64,
            "invalid session size or version"
        );
        if let Some(window) = self.window {
            let [w, h] = window.size;
            ensure!(
                (1..=16384).contains(&w)
                    && (1..=16384).contains(&h)
                    && window.font_size.is_none_or(|n| (8.0..=48.).contains(&n)),
                "invalid window size or zoom"
            );
        }
        for tab in &self.tabs {
            ensure!(
                tab.current < tab.dirs.len()
                    && valid_label(&tab.label)
                    && (tab.pane_labels.is_empty() || tab.pane_labels.len() == tab.dirs.len())
                    && tab.pane_labels.iter().all(|text| valid_label(text)),
                "invalid tab"
            );
            for d in &tab.dirs {
                ensure!(
                    d.is_empty() || Path::new(d).is_absolute(),
                    "relative directory"
                )
            }
            tab.tree(&vec![0; tab.dirs.len()])?;
        }
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self> {
        let value: Self = read_file(path)?;
        value.validate()?;
        Ok(value)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        write_file(path, self)
    }
}

pub const MAX_WINDOWS: usize = 16;
/// Keep the v1 layout for a single window. V2 stores a group in one atomic
/// write so a crash cannot leave half of a tab migration in each file.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Desktop {
    pub version: u8,
    pub active_window: usize,
    pub windows: Vec<Workspace>,
}
impl Desktop {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 2
                && self.windows.len() <= MAX_WINDOWS
                && self.active_window < self.windows.len(),
            "invalid window group"
        );
        for w in &self.windows {
            w.validate()?
        }
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Layout {
            Single(Workspace),
            Group(Desktop),
        }
        let desktop = match read_file(path)? {
            Layout::Single(w) => Self {
                version: 2,
                active_window: 0,
                windows: vec![w],
            },
            Layout::Group(group) => group,
        };
        desktop.validate()?;
        Ok(desktop)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        if let [one] = self.windows.as_slice() {
            one.save(path)
        } else {
            write_file(path, self)
        }
    }
}

fn read_file<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let mut input = String::new();
    let f = File::open(path)?;
    ensure!(f.metadata()?.is_file(), "expected session file");
    f.take(LIMIT + 1).read_to_string(&mut input)?;
    ensure!(input.len() <= LIMIT as usize, "session too large");
    Ok(toml::from_str(&input)?)
}
fn write_file(path: &Path, value: &impl Serialize) -> Result<()> {
    let text = toml::to_string(value)?;
    ensure!(text.len() <= LIMIT as usize, "session too large");
    let dir = path.parent().context("no session directory")?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".workspace-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    let mut f = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let res = (|| -> Result<()> {
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        File::open(dir)?.sync_all()?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(tmp);
    }
    res
}
pub fn path(auto: bool) -> Result<PathBuf> {
    let root = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(".local/state")))
        .context("no state directory")?;
    Ok(state_dir(&root).join(if auto { "last.toml" } else { "saved.toml" }))
}

// Keep all snapshots and the autosave lock together during an upgrade.
fn state_dir(root: &Path) -> PathBuf {
    let current = root.join("hioke");
    let previous = root.join("ember");
    if matches!(current.try_exists(), Ok(false))
        && ["last.toml", "saved.toml", "windows.toml"]
            .iter()
            .any(|file| previous.join(file).is_file())
    {
        previous
    } else {
        current
    }
}
pub fn claim(path: &Path) -> Result<File> {
    fs::create_dir_all(path.parent().context("state directory")?)?;
    let f = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path.with_extension("lock"))?;
    f.try_lock().context("another window owns autosave")?;
    Ok(f)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Workspace {
        let mut t = Split::Leaf(5);
        t.split(5, 6, false);
        t.split(5, 7, true);
        Workspace {
            window: None,
            window_label: "Dev".into(),
            version: 1,
            active: 0,
            tabs: vec![SavedTab {
                pane_labels: vec!["a".into(), "".into(), "c".into()],
                current: 1,
                label: "build".into(),
                zoom: true,
                dirs: vec!["/tmp".into(), "".into(), "/".into()],
                layout: encode(&t, &[5, 6, 7]),
            }],
        }
    }
    #[test]
    fn validate_geometry_and_monitor_bounds() {
        let mut s = sample();
        let mut state = WindowState {
            size: [900, 600],
            position: Some([-1500, 100]),
            font_size: Some(20.),
            maximized: false,
            fullscreen: false,
        };
        assert!(state.visible_on(-1920, 0, 1920, 1080));
        assert!(!state.visible_on(0, 0, 1920, 1080));
        state.position = Some([i32::MAX, i32::MIN]);
        assert!(!state.visible_on(i32::MIN, 0, 1920, 1080));
        for n in [f32::NAN, 0., 49.] {
            s.window = Some(WindowState {
                font_size: Some(n),
                ..state
            });
            assert!(s.validate().is_err());
        }
        for size in [[0, 500], [999, u32::MAX]] {
            s.window = Some(WindowState { size, ..state });
            assert!(s.validate().is_err());
        }
    }
    #[test]
    fn roundtrip_and_lock() {
        let mut s = sample();
        s.window = Some(WindowState {
            size: [880, 532],
            position: Some([-900, 0]),
            font_size: Some(20.5),
            maximized: true,
            fullscreen: false,
        });
        let dir = std::env::temp_dir().join(format!(
            "hioke-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let file = dir.join("last.toml");
        let guard = claim(&file).unwrap();
        assert!(claim(&file).is_err());
        s.save(&file).unwrap();
        let restored = Workspace::load(&file).unwrap();
        assert_eq!(s, restored);
        let tree = restored.tabs[0].tree(&[12, 14, 17]).unwrap();
        assert_eq!(encode(&tree, &[12, 14, 17]), s.tabs[0].layout);
        let mut desktop = Desktop::load(&file).unwrap();
        assert_eq!(desktop.windows.len(), 1);
        desktop.windows.push(sample());
        desktop.active_window = 1;
        desktop.save(&file).unwrap();
        assert_eq!(desktop, Desktop::load(&file).unwrap());
        assert!(Workspace::load(&file).is_err());
        desktop.active_window = 2;
        assert!(desktop.save(&file).is_err());
        assert_eq!(Desktop::load(&file).unwrap().active_window, 1);
        drop(guard);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn optional_titles_are_validated() {
        let mut w = sample();
        w.tabs[0].pane_labels.pop();
        assert!(w.validate().is_err());
        w.tabs[0].pane_labels.clear();
        w.window_label.clear();
        let old = toml::to_string(&w).unwrap();
        assert!(!old.contains("window_label") && !old.contains("pane_labels"));
        assert_eq!(toml::from_str::<Workspace>(&old).unwrap(), w);
        w.window_label.push('\0');
        assert!(w.validate().is_err())
    }
    #[test]
    fn reject_invalid_desktop() {
        let mut d = Desktop {
            version: 2,
            active_window: 0,
            windows: vec![],
        };
        assert!(d.validate().is_err());
        d.windows = (0..MAX_WINDOWS).map(|_| sample()).collect();
        d.validate().unwrap();
        d.windows.push(sample());
        assert!(d.validate().is_err());
        d.windows.pop();
        d.windows[2].tabs[0].layout.clear();
        assert!(d.validate().is_err());
    }
    #[test]
    fn reject_corrupt_layout() {
        for bad in [
            vec![0, 0, 0, 0, 0],
            vec![-100000, 0, -100001, 0, 1],
            vec![i32::MIN, 0, 1, 2, 3],
            vec![1],
        ] {
            let mut s = sample();
            s.tabs[0].layout = bad;
            assert!(s.validate().is_err())
        }
    }
}
