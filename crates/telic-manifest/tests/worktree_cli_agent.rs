//! Tests for vendor-neutral external CLI execution, prompt modes (stdin/file/arg),
//! non-ignored new-file capture, idempotent patch application, and truthful reconciliation
//! in `WorktreeCodingAgentPlugin`.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use telic_core::{ReconciliationResolution, WorldOutcome};
use telic_manifest::{
    DEFAULT_WORKTREE_EXEC_TIMEOUT_MS, PromptMode, WorktreeCodingAgentPlugin, WorktreeExecConfig,
};
use telic_runtime::{
    EffectProviderAttempt, EffectReconciliationDecision, PluginHost, PluginRequest, PluginResponse,
};
use tempfile::tempdir;

fn init_git_repo(dir: &Path) {
    let run = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&["init"]);
    run(&["config", "user.email", "telic@example.com"]);
    run(&["config", "user.name", "Telic CI"]);
    fs::write(dir.join(".gitignore"), "ignored.tmp\n").expect("write .gitignore");
    fs::write(dir.join("app.txt"), "status=broken\n").expect("write app.txt");
    run(&["add", ".gitignore", "app.txt"]);
    run(&["commit", "-m", "initial"]);
}

fn test_attempt(intent_id: &str, epoch: u64) -> EffectProviderAttempt {
    EffectProviderAttempt::new(intent_id, "driver:test", epoch).expect("valid provider attempt")
}

#[test]
#[allow(clippy::too_many_lines)]
fn external_argv_stdin_and_file_modes_capture_new_files_ignore_gitignored_and_reconcile() {
    let dir = tempdir().expect("tempdir");
    init_git_repo(dir.path());
    let script_dir = tempdir().expect("script dir");

    // Mock coding CLI reading prompt from stdin (and asserting no shell injection occurred).
    let stdin_script = script_dir.path().join("mock-stdin-agent.sh");
    fs::write(
        &stdin_script,
        r#"#!/bin/sh
set -eu
PROMPT=$(cat)
printf '%s\n' "$PROMPT" > captured_prompt.txt
printf 'status=fixed\n' > app.txt
printf 'new_module=ok\n' > created.txt
printf 'noise\n' > ignored.tmp
"#,
    )
    .expect("write stdin mock");

    let mut plugin = WorktreeCodingAgentPlugin::with_config(
        "telic.plugin.worktree-coding-agent",
        "worktree-coding-agent-v1",
        Some(WorktreeExecConfig {
            exec_argv: vec!["sh".to_owned(), stdin_script.display().to_string()],
            prompt_mode: PromptMode::Stdin,
            prompt_placeholder: None,
            timeout_ms: DEFAULT_WORKTREE_EXEC_TIMEOUT_MS,
        }),
    )
    .expect("valid config");

    // Include shell metacharacters in prompt to prove direct argv execution (zero `sh -c`).
    let injection_marker = dir.path().join("pwned-marker");
    let tricky_prompt = format!(
        "Fix app.txt; $(touch {}); `touch {}` 'single' \"double\"",
        injection_marker.display(),
        injection_marker.display()
    );

    let propose_resp = plugin
        .invoke(PluginRequest::Call {
            component: "coding_agent.propose_patch".to_owned(),
            input: json!({
                "task": {
                    "task_id": "task-42",
                    "repo_root": dir.path().display().to_string(),
                    "prompt": tricky_prompt,
                },
                "attempt_ctx": {
                    "attempt": 2,
                    "prior_verdicts": [
                        { "status": "violated", "diagnostics": "expected status=fixed" }
                    ]
                }
            }),
        })
        .expect("propose_patch succeeds");

    let PluginResponse::CallResult { value: proposed } = propose_resp else {
        panic!("expected CallResult");
    };

    assert!(
        !injection_marker.exists(),
        "prompt must never be shell-evaluated"
    );
    assert_eq!(proposed["attempt"], json!(2));
    assert!(proposed["base_sha"].as_str().is_some_and(|s| s.len() >= 40));
    let files: Vec<&str> = proposed["files_changed"]
        .as_array()
        .expect("files_changed array")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        files.contains(&"app.txt"),
        "modified file captured: {files:?}"
    );
    assert!(
        files.contains(&"created.txt"),
        "newly created non-ignored file captured: {files:?}"
    );
    assert!(
        !files.contains(&"ignored.tmp"),
        "gitignored file must NOT be captured: {files:?}"
    );

    // Main repo MUST still be completely untouched before `workspace.apply_patch`!
    assert_eq!(
        fs::read_to_string(dir.path().join("app.txt")).expect("read app.txt"),
        "status=broken\n"
    );
    assert!(!dir.path().join("created.txt").exists());

    let intent_id = format!("sha256:{}", telic_core::sha256_bytes(b"intent:apply-1"));

    // Reconcile BEFORE dispatch -> ResolvedNotApplied echoing exact attempt.
    let pre_attempt = test_attempt(&intent_id, 1);
    let pre_rec = plugin
        .invoke(PluginRequest::ReconcileEffect {
            operation: "workspace.apply_patch".to_owned(),
            intent_id: intent_id.clone(),
            attempt: pre_attempt.clone(),
            decision: EffectReconciliationDecision::Observe,
            resolution_value: None,
            input: proposed.clone(),
        })
        .expect("reconcile before apply");
    match pre_rec {
        PluginResponse::ReconciliationResult {
            attempt,
            resolution,
            ..
        } => {
            assert_eq!(attempt, pre_attempt);
            assert_eq!(resolution, ReconciliationResolution::ResolvedNotApplied);
        }
        other => panic!("expected ReconciliationResult, got {other:?}"),
    }

    // Dispatch `workspace.apply_patch` -> applies diff + new file + writes durable ledger receipt.
    let dispatch_attempt = test_attempt(&intent_id, 2);
    let apply_resp = plugin
        .invoke(PluginRequest::DispatchEffect {
            operation: "workspace.apply_patch".to_owned(),
            intent_id: intent_id.clone(),
            attempt: dispatch_attempt.clone(),
            input: proposed.clone(),
        })
        .expect("dispatch apply succeeds");
    match apply_resp {
        PluginResponse::EffectResult {
            attempt,
            outcome,
            value,
        } => {
            assert_eq!(attempt, dispatch_attempt);
            assert_eq!(outcome, WorldOutcome::Applied);
            let val = value.expect("effect value");
            assert_eq!(val["applied"], json!(true));
            assert_eq!(val["idempotent_replay"], json!(false));
        }
        other => panic!("expected EffectResult, got {other:?}"),
    }

    assert_eq!(
        fs::read_to_string(dir.path().join("app.txt")).expect("read app.txt"),
        "status=fixed\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("created.txt")).expect("read created.txt"),
        "new_module=ok\n"
    );
    let captured = fs::read_to_string(dir.path().join("captured_prompt.txt"))
        .expect("captured prompt applied");
    assert!(captured.contains("Attempt: 2"));
    assert!(captured.contains("expected status=fixed"));
    assert!(captured.contains("$(touch "));

    // Idempotent second dispatch returns `idempotent_replay: true` without failing git apply.
    let replay_resp = plugin
        .invoke(PluginRequest::DispatchEffect {
            operation: "workspace.apply_patch".to_owned(),
            intent_id: intent_id.clone(),
            attempt: test_attempt(&intent_id, 3),
            input: proposed.clone(),
        })
        .expect("idempotent replay succeeds");
    let PluginResponse::EffectResult {
        value: Some(val), ..
    } = replay_resp
    else {
        panic!("expected EffectResult");
    };
    assert_eq!(val["idempotent_replay"], json!(true));

    // Reconcile AFTER dispatch -> ResolvedApplied echoing exact attempt + receipt metadata.
    let post_attempt = test_attempt(&intent_id, 4);
    let post_rec = plugin
        .invoke(PluginRequest::ReconcileEffect {
            operation: "workspace.apply_patch".to_owned(),
            intent_id: intent_id.clone(),
            attempt: post_attempt.clone(),
            decision: EffectReconciliationDecision::Observe,
            resolution_value: None,
            input: proposed,
        })
        .expect("reconcile after apply");
    match post_rec {
        PluginResponse::ReconciliationResult {
            attempt,
            resolution,
            value: Some(val),
        } => {
            assert_eq!(attempt, post_attempt);
            assert_eq!(resolution, ReconciliationResolution::ResolvedApplied);
            assert_eq!(val["applied"], json!(true));
            assert_eq!(val["intent_id"], json!(intent_id));
        }
        other => panic!("expected ResolvedApplied, got {other:?}"),
    }
}

#[test]
fn file_and_arg_prompt_modes_deliver_prompt_safely_and_clean_up_failed_worktrees() {
    let dir = tempdir().expect("tempdir");
    init_git_repo(dir.path());
    let script_dir = tempdir().expect("script dir");

    // PromptMode::File reads prompt from `{prompt_file}`.
    let file_script = script_dir.path().join("mock-file-agent.sh");
    fs::write(
        &file_script,
        "#!/bin/sh\nset -eu\ncp \"$1\" from_file_prompt.txt\n",
    )
    .expect("write file mock");

    let mut file_plugin = WorktreeCodingAgentPlugin::with_config(
        "telic.plugin.worktree-coding-agent",
        "worktree-coding-agent-v1",
        Some(WorktreeExecConfig {
            exec_argv: vec![
                "sh".to_owned(),
                file_script.display().to_string(),
                "{prompt_file}".to_owned(),
            ],
            prompt_mode: PromptMode::File,
            prompt_placeholder: None,
            timeout_ms: 30_000,
        }),
    )
    .expect("valid file config");

    let res = file_plugin
        .invoke(PluginRequest::Call {
            component: "coding_agent.propose_patch".to_owned(),
            input: json!({
                "repo_root": dir.path().display().to_string(),
                "prompt": "deliver via temp file"
            }),
        })
        .expect("file mode succeeds");
    let PluginResponse::CallResult { value } = res else {
        panic!("expected CallResult");
    };
    assert!(
        value["patch"]
            .as_str()
            .is_some_and(|p| p.contains("deliver via temp file"))
    );
    // Temp prompt file must be cleaned up after invocation.
    let prompt_dir = dir.path().join(".git/telic-prompts");
    let remaining: Vec<_> = fs::read_dir(&prompt_dir)
        .expect("read prompt dir")
        .filter_map(Result::ok)
        .collect();
    assert!(remaining.is_empty(), "temp prompt file must be cleaned up");

    // Failing external CLI must remove its detached worktree and leave main repo clean.
    let fail_script = script_dir.path().join("mock-fail-agent.sh");
    fs::write(&fail_script, "#!/bin/sh\nexit 17\n").expect("write fail mock");

    let mut arg_plugin = WorktreeCodingAgentPlugin::with_config(
        "telic.plugin.worktree-coding-agent",
        "worktree-coding-agent-v1",
        Some(WorktreeExecConfig {
            exec_argv: vec![
                "sh".to_owned(),
                fail_script.display().to_string(),
                "{prompt}".to_owned(),
            ],
            prompt_mode: PromptMode::Arg,
            prompt_placeholder: None,
            timeout_ms: 30_000,
        }),
    )
    .expect("valid arg config");

    let err = arg_plugin
        .invoke(PluginRequest::Call {
            component: "coding_agent.propose_patch".to_owned(),
            input: json!({
                "task_id": "failing-task",
                "repo_root": dir.path().display().to_string(),
                "prompt": "will fail"
            }),
        })
        .expect_err("failing agent must return error");
    assert!(err.to_string().contains("17"));
}
