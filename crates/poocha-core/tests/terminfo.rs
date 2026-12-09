use std::path::PathBuf;

fn source_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../terminfo/poocha")
}

#[test]
fn terminfo_source_declares_poocha() {
    let source = std::fs::read_to_string(source_path()).unwrap();
    assert!(source.starts_with("poocha|poocha terminal,"));
    assert!(source.contains("colors#256"));
    assert!(source.contains("Tc"));
}

#[cfg(unix)]
#[test]
fn terminfo_compiles_and_reads_back() {
    use std::process::Command;

    if Command::new("tic").arg("--version").output().is_err()
        || Command::new("infocmp").arg("-V").output().is_err()
    {
        return;
    }

    let directory = std::env::temp_dir().join(format!("poocha-terminfo-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let compile = Command::new("tic")
        .arg("-x")
        .arg("-o")
        .arg(&directory)
        .arg(source_path())
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );

    let read = Command::new("infocmp")
        .arg("-x")
        .arg("poocha")
        .env("TERMINFO", &directory)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        read.status.success(),
        "{}",
        String::from_utf8_lossy(&read.stderr)
    );
    let output = String::from_utf8_lossy(&read.stdout);
    assert!(output.contains("poocha|poocha terminal"));
    assert!(output.contains("colors#256") || output.contains("colors#0x100"));
}
