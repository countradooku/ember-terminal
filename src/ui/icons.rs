//! Derive tab icons from the foreground process group. Never read command arguments.
use super::*;

fn foreground(stat: &str) -> Option<u32> {
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(5)?
        .parse::<u32>()
        .ok()
        .filter(|n| *n != 0)
}
pub(super) fn program(pid: u32) -> String {
    let fg = std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| foreground(&s))
        .unwrap_or(pid);
    std::fs::read_to_string(format!("/proc/{fg}/comm"))
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}
type Mask = [u16; 12];
const SHELL: Mask = [
    0, 0xfff, 0x801, 0xb01, 0x981, 0x8c1, 0x981, 0xb7d, 0x801, 0xfff, 0, 0,
];
const EDIT: Mask = [
    0x006, 0x00f, 0x01e, 0x03c, 0x078, 0x0f0, 0x1e0, 0x3c0, 0x780, 0x700, 0, 0xfff,
];
const BRANCH: Mask = [
    0x700, 0x500, 0x70e, 0x20a, 0x20e, 0x204, 0x20c, 0x3f8, 0x200, 0x700, 0x500, 0x700,
];
const BARS: Mask = [
    0, 0x018, 0x018, 0x018, 0x318, 0x318, 0x31b, 0x31b, 0x31b, 0x31b, 0, 0xfff,
];
const REMOTE: Mask = [
    0x3fc, 0x204, 0x294, 0x204, 0x3fc, 0, 0x3fc, 0x204, 0x294, 0x204, 0x3fc, 0,
];
const CODE: Mask = [
    0, 0x010, 0x010, 0x222, 0x424, 0x828, 0x848, 0x444, 0x242, 0x080, 0x080, 0,
];
const BOX: Mask = [
    0x060, 0x198, 0x606, 0x801, 0xe07, 0x999, 0x861, 0x861, 0x861, 0x666, 0x198, 0x060,
];
const PLAY: Mask = [
    0, 0x400, 0x700, 0x7c0, 0x7f0, 0x7fc, 0x7fc, 0x7f0, 0x7c0, 0x700, 0x400, 0,
];
const FILES: Mask = [
    0, 0x780, 0x840, 0x83e, 0x802, 0xfff, 0x801, 0x801, 0x801, 0x801, 0xfff, 0,
];
const LOCK: Mask = [
    0x0f0, 0x108, 0x204, 0x204, 0x204, 0x7fe, 0x7fe, 0x79e, 0x79e, 0x7be, 0x7fe, 0x7fe,
];

fn symbol(name: &str, locked: bool) -> (Mask, u32) {
    if locked {
        return (LOCK, 0xf2c078);
    }
    match name {
        "bash" | "fish" | "zsh" | "sh" | "dash" | "nu" | "tmux" | "ksh" | "pwsh" => {
            (SHELL, 0x74d6d1)
        }
        "vi" | "vim" | "nvim" | "nano" | "hx" | "helix" | "emacs" | "micro" => (EDIT, 0x93d6a5),
        "git" | "lazygit" | "tig" | "gh" => (BRANCH, 0xff9865),
        "htop" | "top" | "btop" | "nvtop" | "btm" | "watch" => (BARS, 0x99f4e3),
        "ssh" | "mosh" | "sftp" | "scp" | "rsync" => (REMOTE, 0xcba6ff),
        "node" | "bun" | "deno" | "ruby" | "lua" => (CODE, 0x93d6a5),
        "cargo" | "rustc" | "make" | "gcc" | "cmake" | "ninja" | "go" => (BOX, 0xffb478),
        "docker" | "podman" | "kubectl" => (BOX, 0x82b3ff),
        "yazi" | "ranger" | "lf" | "mc" | "nnn" => (FILES, 0xf2c078),
        s if s.starts_with("python") || s.starts_with("ipython") => (CODE, 0xffda73),
        _ => (PLAY, 0x9ca9be),
    }
}
pub(super) fn draw(r: &mut Renderer, name: &str, locked: bool, x: i32, y: i32) {
    let (mask, color) = symbol(name, locked);
    let side = (r.cw * 2 - 2).min(r.ch - 2).max(8);
    let pos = |n: i32| (n * side + 6) / 12;
    for (i, bits) in mask.iter().enumerate() {
        let i = i as i32;
        let mut j = 0;
        while j < 12 {
            if bits & (0x800 >> j) == 0 {
                j += 1;
                continue;
            }
            let a = j;
            while j < 12 && bits & (0x800 >> j) != 0 {
                j += 1
            }
            r.rect(
                x + pos(a),
                y + (r.ch - side) / 2 + pos(i),
                pos(j) - pos(a),
                pos(i + 1) - pos(i),
                color,
            )
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_proc_stat_with_unusual_names() {
        assert_eq!(
            foreground("120 (a job) here) S 1 11 22 33 1324 0"),
            Some(1324)
        );
        assert_eq!(foreground("12 (cmd) S 1 11 22 33 -1 0"), None);
        assert_ne!(symbol("bash", false), symbol("vim", false));
    }
}
