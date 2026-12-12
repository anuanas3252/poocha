//! Shell integration: scripts and injection.
//!
//! poocha ships shell scripts in the `shell-integration/` resource
//! directory. `inject` rewrites the shell command of a new pane so the
//! shell loads the poocha script. The scripts send OSC 133 prompt
//! marks and the OSC 7 working directory. The core parses both.
//!
//! Supported shells: bash 5+, zsh, and PowerShell (pwsh/powershell).
//! Any other shell, and a shell with arguments (for example `-c` or
//! `--login`), gets no injection.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use poocha_pty::Command;

/// The name of the resource directory inside the resources root.
const RESOURCE_DIR: &str = "shell-integration";

/// Resolves the resources root: the directory that contains
/// `shell-integration/`. The order is: `$POOCHA_RESOURCES_DIR`, then
/// `<exe dir>/../share/poocha` (installed), then the repo root of a
/// development build (compile-time path). Returns `None` when no
/// candidate has a `shell-integration/` directory.
pub fn resources_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::var_os("POOCHA_RESOURCES_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("../share/poocha"));
    }
    candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")));
    candidates
        .into_iter()
        .find(|dir| dir.join(RESOURCE_DIR).is_dir())
}

/// Injects shell integration into the command. Returns the command
/// unchanged when integration is off, the shell is not supported, or
/// the command has arguments (the shell is then not a plain
/// interactive shell).
pub fn inject(command: Command, resources: &Path, enabled: bool) -> Command {
    if !enabled || !command.args.is_empty() {
        return command;
    }
    let Some(name) = shell_name(&command.program) else {
        return command;
    };
    match name.as_str() {
        "bash" => {
            let mut command = command;
            command.args = vec![
                OsString::from("--rcfile"),
                script_path(resources, "bash/poocha.bash").into_os_string(),
            ];
            with_marks_env(command, resources)
        }
        "zsh" => {
            // The inherited ZDOTDIR is the user's real one. The
            // scripts restore it through POOCHA_ZSH_ZDOTDIR.
            inject_zsh(command, resources, std::env::var_os("ZDOTDIR"))
        }
        "pwsh" | "powershell" => {
            let mut command = command;
            let script = script_path(resources, "pwsh/poocha.ps1");
            command.args = vec![
                OsString::from("-NoExit"),
                OsString::from("-Command"),
                OsString::from(format!(". '{}'", script.display())),
            ];
            with_marks_env(command, resources)
        }
        _ => command,
    }
}

/// The zsh injection, with the inherited ZDOTDIR as a parameter so
/// tests can control it.
fn inject_zsh(command: Command, resources: &Path, inherited_zdotdir: Option<OsString>) -> Command {
    let mut command = with_marks_env(command, resources);
    command.env.push((
        OsString::from("ZDOTDIR"),
        script_path(resources, "zsh").into_os_string(),
    ));
    if let Some(zdotdir) = inherited_zdotdir {
        command
            .env
            .push((OsString::from("POOCHA_ZSH_ZDOTDIR"), zdotdir));
    }
    command
}

/// Adds the marks environment: the integration is on, and the scripts
/// can find the resources root.
fn with_marks_env(mut command: Command, resources: &Path) -> Command {
    command.env.push((
        OsString::from("POOCHA_SHELL_INTEGRATION"),
        OsString::from("1"),
    ));
    command.env.push((
        OsString::from("POOCHA_RESOURCES_DIR"),
        resources.as_os_str().to_os_string(),
    ));
    command
}

/// A path inside the `shell-integration/` directory. `relative` uses
/// `/` separators; the join maps them to the platform separators.
fn script_path(resources: &Path, relative: &str) -> PathBuf {
    let mut path = resources.join(RESOURCE_DIR);
    for part in relative.split('/') {
        path.push(part);
    }
    path
}

/// The shell name of the program: the file name, lowercased, without
/// a `.exe` suffix. Returns `None` when the program has no file name.
fn shell_name(program: &OsString) -> Option<String> {
    let name = Path::new(program).file_name()?.to_str()?.to_lowercase();
    Some(name.strip_suffix(".exe").unwrap_or(&name).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(program: &str) -> Command {
        Command {
            program: OsString::from(program),
            args: Vec::new(),
            env: Vec::new(),
            cwd: None,
        }
    }

    fn env_value<'a>(command: &'a Command, key: &str) -> Option<&'a OsString> {
        command
            .env
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    /// The platform path of a script inside the test resources root.
    fn res_path(relative: &str) -> OsString {
        script_path(Path::new("/tmp/res"), relative).into_os_string()
    }

    fn assert_same(command: &Command, other: &Command) {
        assert_eq!(command.program, other.program);
        assert_eq!(command.args, other.args);
        assert_eq!(command.env, other.env);
    }

    #[test]
    fn plain_bash_gets_rcfile_injection() {
        let command = inject(plain("bash"), Path::new("/tmp/res"), true);
        assert_eq!(command.program, "bash");
        assert_eq!(
            command.args,
            [OsString::from("--rcfile"), res_path("bash/poocha.bash")]
        );
        assert_eq!(
            env_value(&command, "POOCHA_SHELL_INTEGRATION"),
            Some(&OsString::from("1"))
        );
        assert_eq!(
            env_value(&command, "POOCHA_RESOURCES_DIR"),
            Some(&OsString::from("/tmp/res"))
        );
    }

    #[test]
    fn bash_with_c_is_not_touched() {
        let mut command = plain("bash");
        command.args = [OsString::from("-c"), OsString::from("ls")].to_vec();
        let before = command.clone();
        assert_same(&inject(command, Path::new("/tmp/res"), true), &before);
    }

    #[test]
    fn bash_login_shell_is_not_touched() {
        let mut command = plain("bash");
        command.args = [OsString::from("--login")].to_vec();
        let before = command.clone();
        assert_same(&inject(command, Path::new("/tmp/res"), true), &before);
    }

    #[test]
    fn a_shell_path_is_detected() {
        let command = inject(plain("/bin/bash"), Path::new("/tmp/res"), true);
        assert_eq!(command.program, "/bin/bash");
        assert_eq!(command.args.len(), 2);
    }

    #[test]
    fn zsh_gets_zdotdir() {
        let command = inject_zsh(plain("zsh"), Path::new("/tmp/res"), None);
        assert_eq!(command.program, "zsh");
        assert!(command.args.is_empty());
        assert_eq!(env_value(&command, "ZDOTDIR"), Some(&res_path("zsh")));
        assert_eq!(
            env_value(&command, "POOCHA_SHELL_INTEGRATION"),
            Some(&OsString::from("1"))
        );
        assert_eq!(
            env_value(&command, "POOCHA_RESOURCES_DIR"),
            Some(&OsString::from("/tmp/res"))
        );
        // No user ZDOTDIR: the wrapper falls back to HOME at run time.
        assert_eq!(env_value(&command, "POOCHA_ZSH_ZDOTDIR"), None);
    }

    #[test]
    fn zsh_preserves_a_user_zdotdir() {
        let command = inject_zsh(
            plain("zsh"),
            Path::new("/tmp/res"),
            Some(OsString::from("/home/user/zsh")),
        );
        assert_eq!(
            env_value(&command, "POOCHA_ZSH_ZDOTDIR"),
            Some(&OsString::from("/home/user/zsh"))
        );
    }

    #[test]
    fn pwsh_gets_command_injection() {
        for program in ["pwsh", "powershell", "pwsh.exe"] {
            let command = inject(plain(program), Path::new("/tmp/res"), true);
            let script = script_path(Path::new("/tmp/res"), "pwsh/poocha.ps1");
            assert_eq!(
                command.args,
                [
                    OsString::from("-NoExit"),
                    OsString::from("-Command"),
                    OsString::from(format!(". '{}'", script.display())),
                ],
                "program: {program}"
            );
            assert_eq!(
                env_value(&command, "POOCHA_SHELL_INTEGRATION"),
                Some(&OsString::from("1"))
            );
        }
    }

    #[test]
    fn unknown_shell_is_not_touched() {
        // fish integration is a release 2 candidate.
        let command = plain("fish");
        let before = command.clone();
        assert_same(&inject(command, Path::new("/tmp/res"), true), &before);
    }

    #[test]
    fn disabled_is_not_touched() {
        let command = plain("bash");
        let before = command.clone();
        assert_same(&inject(command, Path::new("/tmp/res"), false), &before);
    }

    #[test]
    fn resources_dir_finds_the_dev_scripts() {
        // `cargo test` runs from the repo, so the dev fallback matches.
        let dir = resources_dir().expect("the dev resource directory");
        assert!(dir.join("shell-integration/bash/poocha.bash").is_file());
        assert!(dir.join("shell-integration/zsh/.zshenv").is_file());
        assert!(dir.join("shell-integration/pwsh/poocha.ps1").is_file());
    }

    // PTY-level tests: a real shell runs the injected scripts, and a
    // terminal core parses the output. Unix only; each test skips when
    // the shell is missing.
    #[cfg(unix)]
    mod pty {
        use super::super::{inject, resources_dir};
        use std::ffi::OsString;
        use std::io::{Read, Write};
        use std::sync::mpsc::{RecvTimeoutError, channel};
        use std::time::{Duration, Instant};

        use poocha_core::terminal::{Terminal, TerminalEvent};
        use poocha_pty::{Command, Pty, PtySize};

        /// Finds a program on PATH.
        fn on_path(name: &str) -> bool {
            std::env::var_os("PATH").is_some_and(|path| {
                std::env::split_paths(&path).any(|dir| dir.join(name).is_file())
            })
        }

        /// The bash major version, or `None` when bash is missing.
        fn bash_major() -> Option<u32> {
            let output = std::process::Command::new("bash")
                .args(["-c", "echo ${BASH_VERSINFO[0]}"])
                .output()
                .ok()?;
            String::from_utf8_lossy(&output.stdout).trim().parse().ok()
        }

        /// Runs the shell through `inject` in a temp HOME, sends the
        /// input, and checks the blocks, the OSC 7 report, and the
        /// output markers. `home_files` are startup files in the temp
        /// HOME (name, content). The shell must source them through
        /// the injection, so their output markers prove the user's
        /// real startup files survive.
        fn check_shell(shell: &str, home_files: &[(&str, &str)], input: &[u8], markers: &[&str]) {
            let Some(resources) = resources_dir() else {
                return;
            };
            let home = std::env::temp_dir()
                .join(format!("poocha-shell-test-{}-{shell}", std::process::id()));
            std::fs::create_dir_all(&home).expect("make the test HOME");
            for (name, content) in home_files {
                std::fs::write(home.join(name), content).expect("write the startup file");
            }
            let command = inject(
                Command {
                    program: OsString::from(shell),
                    args: Vec::new(),
                    env: vec![(OsString::from("HOME"), home.clone().into_os_string())],
                    cwd: None,
                },
                &resources,
                true,
            );
            let mut pty = Pty::spawn(&command, PtySize::cells(24, 80)).expect("spawn the shell");
            let mut reader = pty.try_clone().expect("clone the PTY");
            let (tx, rx) = channel::<Vec<u8>>();
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if tx.send(buf[..n].to_vec()).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
            pty.write_all(input).expect("write the commands");

            let mut terminal = Terminal::new(24, 80, 200);
            let mut got_cwd = false;
            let mut captured = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(15);
            let statuses = loop {
                let statuses: Vec<Option<i32>> = terminal
                    .blocks()
                    .blocks()
                    .iter()
                    .map(|block| block.exit_status)
                    .collect();
                let markers_seen = markers
                    .iter()
                    .all(|marker| String::from_utf8_lossy(&captured).contains(marker));
                if got_cwd
                    && statuses.contains(&Some(0))
                    && statuses.contains(&Some(1))
                    && markers_seen
                {
                    break statuses;
                }
                if Instant::now() >= deadline {
                    pty.write_all(b"exit\n").ok();
                    panic!(
                        "{shell}: no complete blocks; statuses: {statuses:?}, cwd: {got_cwd}, markers seen: {markers_seen}"
                    );
                }
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(chunk) => {
                        captured.extend_from_slice(&chunk);
                        for event in terminal.feed(&chunk, 0) {
                            if let TerminalEvent::WorkingDirectory(_) = event {
                                got_cwd = true;
                            }
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break statuses,
                }
            };
            pty.write_all(b"exit\n").ok();
            assert!(
                statuses.contains(&Some(0)),
                "{shell}: statuses {statuses:?}"
            );
            assert!(
                statuses.contains(&Some(1)),
                "{shell}: statuses {statuses:?}"
            );
            assert!(got_cwd, "{shell}: no OSC 7 working directory report");
            let output = String::from_utf8_lossy(&captured);
            for marker in markers {
                assert!(
                    output.contains(marker),
                    "{shell}: no marker {marker:?} in the shell output"
                );
            }

            let _ = std::fs::remove_dir_all(&home);
        }

        #[test]
        fn bash_marks_blocks_and_reports_the_cwd() {
            // The PS0 mark needs bash 5+. bash 3.x gets no C/D marks.
            if bash_major().is_none_or(|major| major < 5) {
                return;
            }
            check_shell("bash", &[], b"true\nfalse\n", &[]);
        }

        #[test]
        fn zsh_marks_blocks_and_reports_the_cwd() {
            if !on_path("zsh") {
                return;
            }
            // The user's real .zshrc must be sourced through the
            // injection (a top-level `local` in the wrapper broke
            // this). The variable and the alias exist only when the
            // file ran.
            check_shell(
                "zsh",
                &[(
                    ".zshrc",
                    "export POOCHA_TEST_USER_ZSHRC=loaded\nalias poocha_test_alias='print alias-works'\n",
                )],
                b"true\nfalse\nprint $POOCHA_TEST_USER_ZSHRC\npoocha_test_alias\n",
                &["loaded", "alias-works"],
            );
        }
    }
}
