//! Tests for poocha-config.

use poocha_config::{Color, Config, Item, load, parse, parse_flag, set_value};

#[test]
fn parses_key_value_lines() {
    let result = parse("font-size = 14\nscrollback-limit = 500\n");
    assert!(result.errors.is_empty());
    assert_eq!(result.items.len(), 2);
    let Item::Entry { key, value, line } = &result.items[0] else {
        panic!("expected an entry");
    };
    assert_eq!(
        (key.as_str(), value.as_str(), *line),
        ("font-size", "14", 1)
    );
}

#[test]
fn skips_comments_and_blank_lines() {
    let result = parse("# a comment\n\nfont-size = 14\n# another\n");
    assert!(result.errors.is_empty());
    assert_eq!(result.items.len(), 1);
}

#[test]
fn reports_unknown_key_with_line_number() {
    let mut config = Config::default();
    let err = config.apply("font-szie", "14", 15).unwrap_err();
    assert_eq!(err.line, 15);
    assert_eq!(err.message, "unknown key \"font-szie\"");
    assert_eq!(err.to_string(), "line 15: unknown key \"font-szie\"");
}

#[test]
fn reports_a_line_with_no_equals_sign() {
    let result = parse("font-size 14\n");
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.errors[0].line, 1);
    assert!(result.errors[0].message.contains("no \"=\""));
}

#[test]
fn repeated_keys_make_a_list() {
    let mut config = Config::default();
    config.apply("font-family", "JetBrains Mono", 1).unwrap();
    config.apply("font-family", "Noto Sans Mono", 2).unwrap();
    assert_eq!(config.font_family, ["JetBrains Mono", "Noto Sans Mono"]);
}

#[test]
fn scalar_keys_replace_the_value() {
    let mut config = Config::default();
    config.apply("font-size", "14", 1).unwrap();
    config.apply("font-size", "18", 2).unwrap();
    assert_eq!(config.font_size, 18.0);
}

#[test]
fn checks_font_size_bounds() {
    let mut config = Config::default();
    assert!(config.apply("font-size", "1", 1).is_err());
    assert!(config.apply("font-size", "abc", 1).is_err());
    assert!(config.apply("font-size", "12.5", 1).is_ok());
}

#[test]
fn parses_hex_and_named_colors() {
    assert_eq!(
        Color::parse("#ff8000").unwrap(),
        Color {
            r: 255,
            g: 128,
            b: 0
        }
    );
    assert_eq!(
        Color::parse("red").unwrap(),
        Color {
            r: 0xcc,
            g: 0,
            b: 0
        }
    );
    assert!(Color::parse("ff8000").is_err());
    assert!(Color::parse("#12345").is_err());
    assert_eq!(Color { r: 1, g: 2, b: 3 }.to_string(), "#010203");
}

#[test]
fn shell_integration_is_on_by_default_and_parses_on_off() {
    let mut config = Config::default();
    assert!(config.shell_integration);
    config.apply("shell-integration", "off", 1).unwrap();
    assert!(!config.shell_integration);
    config.apply("shell-integration", "on", 2).unwrap();
    assert!(config.shell_integration);
    let err = config.apply("shell-integration", "yes", 3).unwrap_err();
    assert_eq!(err.line, 3);
    assert_eq!(err.message, "bad shell-integration \"yes\": use on or off");
}

#[test]
fn parses_a_command_line_flag() {
    assert_eq!(
        parse_flag("--font-size=14").unwrap(),
        ("font-size".to_string(), "14".to_string())
    );
    assert!(parse_flag("font-size=14").is_err());
    assert!(parse_flag("--font-size").is_err());
    assert!(parse_flag("--=14").is_err());
}

#[test]
fn parsing_continues_after_an_error() {
    let result = parse("bad line\nfont-size = 14\n");
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.items.len(), 1);
}

#[test]
fn set_value_replaces_the_first_matching_line() {
    let text = "# my font size\nfont-size = 12\nfont-size = 13\n";
    let out = set_value(text, "font-size", "20");
    assert_eq!(out, "# my font size\nfont-size = 20\nfont-size = 13\n");
}

#[test]
fn set_value_appends_a_new_key() {
    let text = "# my config\nfont-size = 12\n";
    let out = set_value(text, "background", "#101010");
    assert_eq!(out, "# my config\nfont-size = 12\nbackground = #101010\n");
}

#[test]
fn set_value_keeps_comments_and_does_not_touch_them() {
    let text = "# font-size = 99\nfont-size=12\n";
    let out = set_value(text, "font-size", "20");
    assert_eq!(out, "# font-size = 99\nfont-size= 20\n");
}

#[test]
fn load_reads_a_file() {
    let dir = std::env::temp_dir().join(format!("poocha-config-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config");
    std::fs::write(&path, "font-size = 17\n").unwrap();
    let (config, errors) = load(&path);
    assert!(errors.is_empty());
    assert_eq!(config.font_size, 17.0);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn load_reports_a_missing_file() {
    let (_, errors) = load(std::path::Path::new("/no/such/poocha-config-file"));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].line, 0);
    assert!(errors[0].message.contains("cannot read"));
}

#[test]
fn include_loads_another_file_in_line_order() {
    let dir = std::env::temp_dir().join(format!("poocha-config-inc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("theme"), "background = #111111\nfont-size = 20\n").unwrap();
    // The include sits between two font-size lines. The last one wins.
    std::fs::write(
        dir.join("config"),
        "font-size = 12\ninclude = theme\nfont-size = 15\n",
    )
    .unwrap();
    let (config, errors) = load(&dir.join("config"));
    assert!(errors.is_empty());
    assert_eq!(config.font_size, 15.0);
    assert_eq!(
        config.background,
        Color {
            r: 0x11,
            g: 0x11,
            b: 0x11
        }
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn include_cycles_do_not_loop() {
    let dir = std::env::temp_dir().join(format!("poocha-config-cycle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a"), "include = b\nfont-size = 12\n").unwrap();
    std::fs::write(dir.join("b"), "include = a\nbackground = #111111\n").unwrap();
    let (config, errors) = load(&dir.join("a"));
    assert!(errors.is_empty());
    assert_eq!(config.font_size, 12.0);
    assert_eq!(
        config.background,
        Color {
            r: 0x11,
            g: 0x11,
            b: 0x11
        }
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_missing_include_is_an_error() {
    let dir = std::env::temp_dir().join(format!("poocha-config-miss-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config"), "include = not-there\n").unwrap();
    let (_, errors) = load(&dir.join("config"));
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("cannot read"));
    std::fs::remove_dir_all(&dir).ok();
}
