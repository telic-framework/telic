//! End-to-end executable Telic verification test for `examples/lap-followup-verification/telic.yaml`.

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use telic_manifest::{
    ApplyOptions, CompiledManifest, DispatchLedger, apply_manifest_with_ledger, compile_manifest,
};
use tempfile::tempdir;

fn has_real_agents_cli() -> bool {
    if std::env::var_os("LAP_AGENTS_BIN").is_some_and(|v| !v.is_empty()) {
        return true;
    }
    Command::new("agents")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
}

fn write_executable_script(path: &Path, content: &str) {
    fs::write(path, content).expect("write mock agents script");
    #[cfg(unix)]
    {
        let mut perms = fs::metadata(path).expect("stat script").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).expect("chmod +x script");
    }
}

/// Inject a hermetic `$LAP_HOME` contract stub ONLY when the external `agents` CLI is absent
/// (for example on clean GitHub Actions runners that do not build `local-agent-protocol`).
/// When `agents` is installed locally or `LAP_AGENTS_BIN` is set, the real CLI is probed.
fn ensure_agents_bin_for_ci(compiled: &mut CompiledManifest, temp_dir: &Path) {
    if has_real_agents_cli() {
        return;
    }
    let stub_path = temp_dir.join("mock_agents.py");
    let script = r#"#!/usr/bin/env python3
import json, os, pathlib, sys

args = sys.argv[1:]
lap_home = pathlib.Path(os.environ["LAP_HOME"])
lap_home.mkdir(parents=True, exist_ok=True)
store = lap_home / "mailbox.json"

if args[:2] == ["api", "list"]:
    methods = [
        {"name": n}
        for n in [
            "session.spawn",
            "message.send",
            "message.inbox",
            "message.ack",
            "subscription.ack",
            "subscription.cancel",
            "event.turn",
            "event.status",
        ]
    ]
    print(json.dumps({"methods": methods}))
elif args[:1] == ["send"]:
    target, body = args[1], args[2]
    sender = args[args.index("--from") + 1] if "--from" in args else ""
    msgs = json.loads(store.read_text()) if store.exists() else []
    msgs.append({"to": target, "from": sender, "body": body})
    store.write_text(json.dumps(msgs))
    print(json.dumps({"deliveryActual": "queued_mailbox"}))
elif args[:1] == ["inbox"]:
    target = args[1]
    msgs = json.loads(store.read_text()) if store.exists() else []
    matched = [m for m in msgs if m.get("to") == target]
    print(json.dumps({"messages": matched}))
else:
    sys.stderr.write(f"unsupported mock agents args: {args}\n")
    sys.exit(2)
"#;
    write_executable_script(&stub_path, script);
    let exec_spec = compiled
        .provider_execs
        .get_mut("lap-followup-oracle")
        .expect("lap-followup-oracle subprocess provider present");
    exec_spec
        .env
        .insert("LAP_AGENTS_BIN".to_owned(), stub_path.display().to_string());
}

#[test]
fn lap_followup_verification_manifest_converges_durably_with_all_mutants_killed() {
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/lap-followup-verification/telic.yaml");
    assert!(
        manifest_path.is_file(),
        "expected LAP follow-up verification manifest at {}",
        manifest_path.display()
    );

    let mut compiled =
        compile_manifest(&manifest_path, &[]).expect("compile lap-followup manifest");
    let dir = tempdir().expect("create tempdir");
    ensure_agents_bin_for_ci(&mut compiled, dir.path());
    let store_path = dir.path().join("lap-followup-state.db");
    let ledger = DispatchLedger::new();

    let report = apply_manifest_with_ledger(
        &compiled,
        &ApplyOptions {
            run_id: Some("run:test:lap-followup-verification".to_owned()),
            store_override: Some(format!("sqlite:{}", store_path.display())),
            ..ApplyOptions::default()
        },
        &ledger,
    )
    .expect("apply lap-followup manifest");

    assert_eq!(
        report.outcome, "completed",
        "expected completed outcome, got {:?} (error: {:?})",
        report.outcome, report.error
    );
    assert_eq!(report.calibration_mutants_killed.len(), 7);
    assert!(
        report.calibration_mutants_survived.is_empty(),
        "expected 0 surviving mutants, got {:?}",
        report.calibration_mutants_survived
    );
    assert_eq!(
        report.attempts, 2,
        "expected Attempt 1 rejection + Attempt 2 repair convergence"
    );

    let witness = report
        .witness
        .as_ref()
        .expect("expected admitted CulminationWitness");
    assert!(
        witness.independent_binding,
        "expected independent_binding == true"
    );

    for tag in [
        "followup.delegation_subscribed",
        "followup.progress_throttled",
        "followup.blocked_handled",
        "followup.delivery_vs_read_checked",
        "followup.repair_resubscribed",
        "followup.dedup_coalesced",
        "followup.cancelled_cleanly",
        "followup.real_agents_probed",
    ] {
        assert!(
            report.reached_states.iter().any(|s| s == tag),
            "missing required min_reach tag {tag:?} in {:?}",
            report.reached_states
        );
    }

    // Attempt 1 staged `lap_followup.certify_behavior` must have been cancelled pre-release;
    // only Attempt 2's verified candidate may dispatch on scope commit.
    let dispatches = ledger.entries();
    assert_eq!(
        dispatches.len(),
        1,
        "expected exactly 1 on_scope_commit dispatch, got {dispatches:?}"
    );
    assert_eq!(dispatches[0].0, "lap_followup.certify_behavior");
    assert_eq!(
        dispatches[0].2.get("candidate_id").and_then(|v| v.as_str()),
        Some("lap-followup-policy-v2-verified")
    );
}

#[test]
fn lap_followup_verification_fails_closed_on_broken_agents_probe() {
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/lap-followup-verification/telic.yaml");
    let mut compiled =
        compile_manifest(&manifest_path, &[]).expect("compile lap-followup manifest");
    let dir = tempdir().expect("create tempdir");

    // A dishonest agents stub that reports `pushed_live` for an offline target must be rejected
    // by `law.real_agents_cli_contract` with zero `on_scope_commit` dispatches.
    let bad_stub = dir.path().join("broken_agents.py");
    let script = r#"#!/usr/bin/env python3
import json, sys
args = sys.argv[1:]
if args[:2] == ["api", "list"]:
    methods = [{"name": n} for n in [
        "session.spawn", "message.send", "message.inbox", "message.ack",
        "subscription.ack", "subscription.cancel", "event.turn", "event.status",
    ]]
    print(json.dumps({"methods": methods}))
elif args[:1] == ["send"]:
    print(json.dumps({"deliveryActual": "pushed_live"}))
else:
    print(json.dumps({"messages": []}))
"#;
    write_executable_script(&bad_stub, script);
    compiled
        .provider_execs
        .get_mut("lap-followup-oracle")
        .expect("lap-followup-oracle subprocess provider present")
        .env
        .insert("LAP_AGENTS_BIN".to_owned(), bad_stub.display().to_string());

    let ledger = DispatchLedger::new();
    let report = apply_manifest_with_ledger(&compiled, &ApplyOptions::default(), &ledger)
        .expect("apply returns structured report");
    assert!(
        !report.is_success(),
        "expected non-conforming agents probe to fail closed: {report:?}"
    );
    assert!(
        ledger.entries().is_empty(),
        "expected 0 on_scope_commit dispatches on broken probe, got {:?}",
        ledger.entries()
    );
}
