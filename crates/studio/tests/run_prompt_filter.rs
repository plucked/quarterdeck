#![cfg(unix)]

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use qd_studio::{
    AgentProgress, AgentRunError, CandidateDiff, ClaudeModel, PromptFilterAnswer,
    PromptFilterCandidate,
    PromptFilterMatch, PromptFilterRun, run_prompt_filter,
};

/// A filter repairs a rejected mark through the real endpoint, reads its
/// diffs from its own folder, and returns only the sealed matches.
#[test]
fn repairs_marks_and_returns_the_sealed_matches() {
    // Set up: candidates with diffs, one without, one unmatchable, and two hostile paths.
    let home = tempfile::tempdir().unwrap();
    let program = fake_program(home.path(), "success");
    let absolute = home.path().join("absolute-escape");
    let candidates = candidates(&absolute);
    let mut progress = Vec::new();

    // Act.
    let result = run_prompt_filter(
        &program,
        "Synthetic prompt",
        run(&candidates, ClaudeModel::Sonnet),
        &AtomicBool::new(false),
        &mut |event| progress.push(event),
    )
    .unwrap();

    // Expect: the sealed match, its receipt echoed, and progress for each mutation.
    assert_eq!(
        result.matches,
        [PromptFilterMatch {
            path: "README.md".into(),
            reason: "Only fixes typos.".into(),
        }]
    );
    assert!(result.validation_receipt.starts_with("prompt-filter-v1:"));
    assert_eq!(
        result.answer.output["validation_receipt"],
        result.validation_receipt
    );
    // Only the files the agent can judge are in the inventory: not the
    // unmatchable one, nor the two whose diff file could not be written.
    assert!(progress.contains(&AgentProgress::Filtering {
        matched: 2,
        total_files: 3
    }));
    assert_eq!(
        progress
            .iter()
            .rev()
            .find(|event| matches!(event, AgentProgress::Filtering { .. })),
        Some(&AgentProgress::Filtering {
            matched: 1,
            total_files: 3
        })
    );

    // Expect: the run's folder held exactly the safe diffs, each headed by its path, and nothing escaped it.
    let files: BTreeMap<String, String> =
        serde_json::from_str(&std::fs::read_to_string(home.path().join("files.json")).unwrap())
            .unwrap();
    assert_eq!(
        files,
        BTreeMap::from([
            (
                "diffs/README.md.diff".to_owned(),
                "path: README.md\nREADME listing\n".to_owned()
            ),
            (
                "diffs/src/lib.rs.diff".to_owned(),
                "path: src/lib.rs\nlib listing\n".to_owned()
            ),
        ])
    );
    assert!(!absolute.with_extension("diff").exists());
    assert_eq!(
        std::fs::read_to_string(home.path().join("prompt.txt")).unwrap(),
        "Synthetic prompt"
    );

    // Expect: the chosen model, the workspace tools, the MCP grants and the isolation flags.
    let arguments = arguments(home.path());
    assert_eq!(flag_value(&arguments, "--model"), "sonnet");
    assert_eq!(flag_value(&arguments, "--tools"), "Read,Grep,Glob,Agent");
    let permissions = flag_value(&arguments, "--allowedTools");
    for tool in [
        "Read",
        "Grep",
        "Glob",
        "Agent",
        "mcp__quarterdeck_run__filter_finish",
    ] {
        assert!(
            permissions.split(',').any(|granted| granted == tool),
            "{tool}"
        );
    }
    assert!(!permissions.contains("filter_read_diff"));
    for forbidden in ["--effort", "--safe-mode", "--bare", "--max-budget-usd"] {
        assert!(
            !arguments.iter().any(|argument| argument == forbidden),
            "{forbidden}"
        );
    }
    for flag in [
        "--restricted",
        "--strict-mcp-config",
        "--no-session-persistence",
    ] {
        assert!(arguments.iter().any(|argument| argument == flag), "{flag}");
    }
    assert_cleaned_up(home.path());
}

/// Another model is passed by its own alias.
#[test]
fn passes_the_chosen_model() {
    let home = tempfile::tempdir().unwrap();
    let program = fake_program(home.path(), "success");
    let candidates = candidates(&home.path().join("absolute-escape"));
    run_prompt_filter(
        &program,
        "Synthetic",
        run(&candidates, ClaudeModel::Haiku),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    let arguments = arguments(home.path());
    assert_eq!(flag_value(&arguments, "--model"), "haiku");
    assert!(!arguments.iter().any(|argument| argument == "--effort"));
}

/// A run without a finish, with a different receipt, or with a failed exit returns nothing.
#[test]
fn rejects_unfinished_or_mismatched_runs() {
    for mode in ["no_finish", "wrong_receipt", "failed_exit"] {
        let home = tempfile::tempdir().unwrap();
        let program = fake_program(home.path(), mode);
        let candidates = candidates(&home.path().join("absolute-escape"));
        let result: Result<PromptFilterAnswer, _> = run_prompt_filter(
            &program,
            "Synthetic",
            run(&candidates, ClaudeModel::Sonnet),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(result.is_err(), "accepted mode {mode}");
        assert_cleaned_up(home.path());
    }
}

/// Cancelling a silent run stops it promptly, closes its endpoint and removes its folder.
#[test]
fn cancellation_cleans_up() {
    let home = tempfile::tempdir().unwrap();
    let program = fake_program(home.path(), "cancel");
    let candidates = candidates(&home.path().join("absolute-escape"));
    let cancel = Arc::new(AtomicBool::new(false));
    let trigger = Arc::clone(&cancel);
    let endpoint_file = home.path().join("endpoint.txt");
    let started = Instant::now();
    let timer = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !endpoint_file.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        trigger.store(true, Ordering::Relaxed);
    });
    let result = run_prompt_filter(
        &program,
        "Synthetic",
        run(&candidates, ClaudeModel::Sonnet),
        &cancel,
        &mut |_| {},
    );
    timer.join().unwrap();
    assert!(matches!(result, Err(AgentRunError::Cancelled)));
    assert!(started.elapsed() < Duration::from_secs(7));
    assert_cleaned_up(home.path());
}

/// Two files with diffs, one without, one unmatchable, one leaving the
/// folder by `..` and one absolute.
fn candidates(absolute: &Path) -> Vec<PromptFilterCandidate> {
    let candidate = |path: &str, diff: CandidateDiff| PromptFilterCandidate {
        path: path.into(),
        diff,
    };
    let file = |listing: &str| CandidateDiff::File(listing.into());
    vec![
        candidate("src/lib.rs", file("lib listing\n")),
        candidate("README.md", file("README listing\n")),
        candidate("logo.png", CandidateDiff::NoFile),
        candidate("hidden.rs", CandidateDiff::Unmatchable),
        candidate("../escape.rs", file("escaped\n")),
        candidate(absolute.to_str().unwrap(), file("escaped\n")),
    ]
}

fn run(candidates: &[PromptFilterCandidate], model: ClaudeModel) -> PromptFilterRun<'_> {
    PromptFilterRun {
        run_id: "offline-run",
        snapshot_id: "offline-snapshot",
        candidates,
        model,
    }
}

/// Installs the offline fake CLI and its mode in `home`, apart from the run's folder.
fn fake_program(home: &Path, mode: &str) -> PathBuf {
    let program = home.join("fake-claude");
    std::fs::write(&program, include_str!("fixtures/filter_fake_claude.py")).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::write(home.join("mode.txt"), mode).unwrap();
    program
}

fn arguments(home: &Path) -> Vec<String> {
    serde_json::from_str(&std::fs::read_to_string(home.join("arguments.json")).unwrap()).unwrap()
}

fn flag_value<'a>(arguments: &'a [String], name: &str) -> &'a str {
    let position = arguments
        .iter()
        .position(|argument| argument == name)
        .unwrap();
    &arguments[position + 1]
}

/// The run's folder is gone and no listening socket is left behind.
fn assert_cleaned_up(home: &Path) {
    let folder = std::fs::read_to_string(home.join("cwd.txt")).unwrap();
    assert!(!Path::new(&folder).exists(), "{folder} still exists");
    let endpoint = std::fs::read_to_string(home.join("endpoint.txt")).unwrap();
    let address = endpoint
        .strip_prefix("http://")
        .unwrap()
        .strip_suffix("/mcp")
        .unwrap();
    assert!(
        std::net::TcpStream::connect_timeout(&address.parse().unwrap(), Duration::from_millis(100))
            .is_err()
    );
}
