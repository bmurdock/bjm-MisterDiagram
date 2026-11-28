//! Discover the scripting interface and keep unsaved notices separate from JSON output.
use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_misterdiagram")).args(args).output().unwrap()
}

#[test]
fn command_help_is_successful_and_includes_a_matching_example() {
    let top = cli(&["--help"]);
    assert!(top.status.success());
    let overview = String::from_utf8(top.stdout).unwrap();
    for command in ["info", "sheet", "corpus", "corpus check", "run", "describe", "commands", "render", "convert", "mcp"] {
        assert!(overview.contains(command));
        let mut args: Vec<_> = command.split_whitespace().collect();
        args.push("--help");
        let output = cli(&args);
        assert!(output.status.success(), "{command}: {:?}", output.stderr);
        assert!(output.stderr.is_empty(), "{command}");
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains(&format!("Example\n  misterdiagram {command}")), "{command}: {help}");
    }
    for args in [&["invalid", "--help"][..], &["describe"], &["run", "--cmd", "invalid"], &["sheet", "x", "--page", "abc"]] {
        let output = cli(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains("usage:"));
    }
}

#[test]
fn short_catalog_exposes_every_command_in_order() {
    let output = cli(&["commands", "--list"]);
    assert!(output.status.success());
    let list = String::from_utf8(output.stdout).unwrap();
    let ids = list.lines().map(|line| line.split_whitespace().next().unwrap()).collect::<Vec<_>>();
    let mut expected = misterdiagram_engine::command_specs().iter().map(|spec| spec.id).collect::<Vec<_>>();
    expected.sort_unstable();
    assert_eq!(ids, expected);
    assert!(!list.contains("properties"));
}

#[test]
fn run_reports_only_unsaved_editable_changes() {
    let dir = std::env::temp_dir().join(format!("misterdiagram-cli-save-notice-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("drawing.vsdx");
    let saved = saved.to_str().unwrap();
    let export = format!("file.export={}", serde_json::json!({"path":dir.join("drawing.svg")}));
    let save_command = format!("file.save={}", serde_json::json!({"path":saved}));
    let edit = r#"page.add={"name":"Network"}"#;
    for (args, dirty) in [
        (vec!["--cmd", edit], true),
        (vec!["--cmd", edit, "--cmd", &export], true),
        (vec!["--cmd", edit, "--cmd", "edit.undo={}"], false),
        (vec!["--cmd", edit, "--save", saved], false),
        (vec!["--open", saved, "--cmd", "document.inspect={}"], false),
        (vec!["--open", saved, "--cmd", &export], false),
        (vec!["--cmd", edit, "--cmd", &save_command], false),
        (vec!["--cmd", &save_command, "--cmd", edit], true),
    ] {
        let mut command = vec!["run"];
        command.extend(args);
        let output = cli(&command);
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{command:?}: {stderr}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(!stdout.is_empty());
        for line in stdout.lines() {
            assert!(serde_json::from_str::<serde_json::Value>(line).unwrap()["command"].is_string(), "{command:?}");
        }
        if dirty {
            assert!(stderr.contains("unsaved changes") && stderr.contains("--save"), "{command:?}: {stderr}");
        } else {
            assert!(stderr.is_empty(), "{command:?}: {stderr}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
