//! poocha: the terminal emulator.
//!
//! Start with `poocha`. Config overrides use `--key=value`, for
//! example `poocha --font-size=16`.

mod app;
mod base64;
// Task 4 uses this module. Task 5 uses the split and focus methods.
#[allow(dead_code)]
mod layout;
mod pane;
mod paths;
// Task 4 uses this module. Task 6 uses the tab switch methods.
#[allow(dead_code)]
mod tabs;

use std::process::ExitCode;

fn main() -> ExitCode {
    install_panic_hook();

    let mut flags = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--help" || arg == "-h" {
            println!("Usage: poocha [--key=value ...]");
            println!("Config file: {}", paths::config_path().display());
            return ExitCode::SUCCESS;
        }
        let Some(flag) = arg.strip_prefix("--") else {
            eprintln!("poocha: unknown argument \"{arg}\" (use --key=value)");
            return ExitCode::FAILURE;
        };
        match poocha_config::parse_flag(flag) {
            Ok(pair) => flags.push(pair),
            Err(error) => {
                eprintln!("poocha: bad flag \"{arg}\": {error}");
                return ExitCode::FAILURE;
            }
        }
    }

    let app = match app::App::new(flags) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("poocha: {error}");
            return ExitCode::FAILURE;
        }
    };
    match app.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("poocha: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The crash reporter (feature 21). A panic writes a text file with
/// the backtrace to the crash directory. The file stays on the
/// machine; poocha never uploads it.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let text = format!("{info}\n\nBacktrace:\n{backtrace}");
        let dir = paths::crash_dir();
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if std::fs::create_dir_all(&dir).is_ok() {
            let _ = std::fs::write(dir.join(format!("crash-{seconds}.txt")), text);
        }
        default_hook(info);
    }));
}
