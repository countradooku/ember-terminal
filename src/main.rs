#![forbid(unsafe_code)]
use hioke_config::Settings;
use hioke_gpu as gpu;
use hioke_session as session;
mod ui;
use anyhow::{Context, Result, bail, ensure};
use hioke_desktop::quick::{Owner, Visibility};
impl From<hioke_access::Event> for AppEvent {
    fn from(e: hioke_access::Event) -> Self {
        Self::Access(Box::new(e))
    }
}
enum AppEvent {
    Global(u64, String, Option<String>),
    Notification(u64, Option<String>),
    Access(Box<hioke_access::Event>),
    Quick(Visibility),
    #[cfg(target_os = "macos")]
    Menu(usize),
    LaunchFailed(winit::window::WindowId),
    Terminal(session::Notice),
    Scheme(u64, Option<bool>),
}
use std::path::PathBuf;
use winit::event_loop::EventLoop;
struct Args {
    quick: Option<Visibility>,
    settings: Settings,
    fresh: bool,
    hold: bool,
    class: String,
    title: String,
    config_path: Option<PathBuf>,
    grid: Option<(u32, u32)>,
    command: Vec<String>,
    cwd: Option<PathBuf>,
}
impl Args {
    fn parse() -> Result<Self> {
        let mut path = Settings::path().filter(|p| p.exists());
        let mut grid = None;
        let mut cwd = None;
        let mut fresh = false;
        let mut hold = false;
        let mut quick = None;
        let mut class = "hioke".to_string();
        let mut title = String::new();
        let mut list = None;
        let mut command = Vec::new();
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--config" => path = Some(args.next().context("missing config path")?.into()),
                "--no-config" => path = None,
                "--fresh" => fresh = true,
                "--quick-terminal" | "--quick-terminal=toggle" => quick = Some(Visibility::Toggle),
                "--quick-terminal=show" => quick = Some(Visibility::Show),
                "--quick-terminal=hide" => quick = Some(Visibility::Hide),
                "--hold" | "--wait-after-command" => hold = true,
                "--class" => class = args.next().context("missing class")?,
                "--title" | "-T" => title = args.next().context("missing title")?,
                a if a.starts_with("--class=") => class = a[8..].to_string(),
                a if a.starts_with("--title=") => title = a[8..].to_string(),
                a if a.starts_with("--working-directory=") => {
                    let p = PathBuf::from(&a[20..]).canonicalize()?;
                    ensure!(p.is_dir(), "expected directory");
                    cwd = Some(p)
                }
                "--check-config" | "--list-shells" | "--list-themes" | "--list-actions"
                | "--list-fonts" => list = Some(a),
                "--grid" => {
                    let s = args.next().context("missing grid size")?;
                    let (x, y) = s.split_once('x').context("use --grid COLSxROWS")?;
                    let (x, y) = (x.parse()?, y.parse()?);
                    ensure!(
                        (2..=1024).contains(&x) && (1..=512).contains(&y),
                        "grid out of range"
                    );
                    grid = Some((x, y));
                }
                "--working-directory" | "-d" => {
                    let p =
                        PathBuf::from(args.next().context("directory required")?).canonicalize()?;
                    ensure!(p.is_dir(), "expected directory");
                    cwd = Some(p)
                }
                "-e" | "--" => {
                    command = args.collect();
                    ensure!(!command.is_empty(), "program required");
                    break;
                }
                "-h" | "--help" => {
                    let keys = if cfg!(target_os = "macos") {
                        "Cmd+, opens Settings. Cmd+Shift+P opens the command palette."
                    } else {
                        "Ctrl+, opens Settings. Ctrl+Shift+P opens the command palette."
                    };
                    println!(
                        "Hioke • A Vulkan and Metal terminal for Linux and macOS\nhioke [--fresh] [--quick-terminal[=show|hide|toggle]] [--config FILE | --no-config] [--grid COLSxROWS] [--class ID] [--title TITLE] [--hold] [-d DIR] [-e PROGRAM [ARG ...]]\nhioke [--config FILE] --check-config | --list-actions | --list-shells | --list-themes | --list-fonts\n{keys}"
                    );
                    std::process::exit(0)
                }
                "-V" | "--version" => {
                    println!("Hioke {}", env!("CARGO_PKG_VERSION"));
                    std::process::exit(0)
                }
                _ => bail!("unknown option {a} (see --help)"),
            }
        }
        if let Some(action) = list {
            use std::io::Write;
            let out = std::io::stdout();
            let mut out = out.lock();
            match action.as_str() {
                "--check-config" => {
                    let settings = Settings::load(path)?;
                    ui::validate_bindings(&settings)?;
                    writeln!(out, "Configuration OK")?
                }
                "--list-actions" => {
                    for line in ui::actions() {
                        if writeln!(out, "{line}").is_err() {
                            break;
                        }
                    }
                }
                "--list-shells" => {
                    for (name, cmd) in Settings::load(path)?.launchers() {
                        if writeln!(out, "{name}\t{cmd:?}").is_err() {
                            break;
                        }
                    }
                }
                "--list-fonts" => {
                    for name in gpu::monospace_fonts() {
                        if writeln!(out, "{name}").is_err() {
                            break;
                        }
                    }
                }
                _ => {
                    for name in hioke_settings::theme_names() {
                        if writeln!(out, "{name}").is_err() {
                            break;
                        }
                    }
                }
            }
            std::process::exit(0)
        }
        ensure!(
            !class.is_empty()
                && class.len() <= 255
                && class
                    .bytes()
                    .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'.' | b'-' | b'_')),
            "invalid application ID"
        );
        ensure!(
            title.len() <= 1024 && !title.contains(char::is_control),
            "invalid window title"
        );
        let settings = Settings::load(path.clone())?;
        ui::validate_bindings(&settings)?;
        ensure!(
            quick.is_none() || grid.is_none(),
            "Quick terminals use quick_terminal_size instead of --grid"
        );
        Ok(Self {
            quick,
            fresh,
            hold,
            class,
            title,
            config_path: path.clone().or_else(Settings::path),
            settings,
            grid,
            command,
            cwd,
        })
    }
}
fn main() -> Result<()> {
    #[cfg(target_os = "macos")]
    hioke_macos::process::follow_bundle_link();
    let args = Args::parse()?;
    let _owner = if let Some(request) = args.quick {
        let Some(owner) = Owner::acquire(
            &args.class,
            request,
            !args.command.is_empty() || args.cwd.is_some() || args.hold || !args.title.is_empty(),
        )?
        else {
            return Ok(());
        };
        Some(owner)
    } else {
        None
    };
    let mut builder = EventLoop::<AppEvent>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        hioke_macos::repeat_held_keys();
        builder.with_default_menu(false);
        // The panel is a separate process without a Dock icon of its own.
        builder.with_activation_policy(if args.quick.is_some() {
            ActivationPolicy::Accessory
        } else {
            ActivationPolicy::Regular
        });
    }
    let el = builder.build()?;
    if let Some(owner) = &_owner {
        let proxy = el.create_proxy();
        owner.listen(move |v| proxy.send_event(AppEvent::Quick(v)).is_ok())?;
    }
    let mut app = ui::windows::App::new(args, el.create_proxy());
    el.run_app(&mut app)?;
    app.result()
}
