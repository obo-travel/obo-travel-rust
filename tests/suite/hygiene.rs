//! Checks of the repository itself.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if name != ".git" && name != "target" {
                files(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

fn repo_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    files(&root(), &mut out);
    out
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|_| panic!("missing {path}"))
}

#[test]
fn required_files_exist() {
    for name in [
        "README.md",
        "LICENSE",
        "SECURITY.md",
        "CHANGELOG.md",
        ".gitignore",
        "Cargo.toml",
        "Cargo.lock",
        ".github/workflows/tests.yml",
        "examples/quickstart.rs",
        "examples/live_search.rs",
    ] {
        assert!(root().join(name).is_file(), "missing {name}");
    }
    let license = read("LICENSE");
    assert!(license.starts_with("MIT License"));
    assert!(license.contains("Copyright (c) 2026 OneBookingOnline.com"));
    let manifest = read("Cargo.toml");
    assert!(manifest.contains("publish = false"));
    assert!(manifest.contains("default-features = false"));
}

#[test]
fn no_long_dashes_or_emoji() {
    let all = repo_files();
    assert!(all.len() > 25, "only {} files found", all.len());
    for path in all {
        let bytes = fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let shown = path.strip_prefix(root()).unwrap().display();
        assert!(
            !text.contains('\u{2013}') && !text.contains('\u{2014}'),
            "{shown} contains an en or em dash"
        );
        let emoji = text.chars().any(|c| {
            let cp = c as u32;
            (0x1F000..=0x1FAFF).contains(&cp) || (0x2600..=0x27BF).contains(&cp) || cp == 0xFE0F
        });
        assert!(!emoji, "{shown} contains an emoji");
    }
}

#[test]
fn the_library_never_waits() {
    let mut code = Vec::new();
    files(&root().join("src"), &mut code);
    assert!(code.len() >= 5, "only {} files checked", code.len());
    for path in code {
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("sleep"), "{} mentions sleep", path.display());
    }
}

#[test]
fn the_readme_links_at_most_three_times_to_the_site() {
    let count = read("README.md").matches("onebookingonline.com").count();
    assert!(count <= 3, "README names the site {count} times, at most 3");
}

#[test]
fn the_workflow_runs_on_push_and_pull_request_only() {
    let workflow = read(".github/workflows/tests.yml");
    assert!(!workflow.contains("schedule") && !workflow.contains("cron"));
    for want in [
        "push:",
        "pull_request:",
        "contents: read",
        "actions/checkout@v5",
        "rust:1.85",
        "rust:1.90",
        "rustup component add clippy rustfmt",
        "cargo fmt --check",
        "cargo clippy --all-targets --locked -- -D warnings",
        "cargo test --locked",
        "cargo build --examples --locked",
    ] {
        assert!(workflow.contains(want), "the workflow misses {want}");
    }
}
