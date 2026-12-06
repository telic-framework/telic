# LAP Active Continuous Follow-Up — Executable Telic Verification

This example defines a self-contained, executable `telic.manifest/1` verification workflow for Local Agent Protocol (LAP) active continuous follow-up behavior, using Telic's external subprocess `oracle.calibrate` gate, `independent_binding: true`, deferred `on_scope_commit` mutation gating, and durable SQLite `CulminationWitness` admission.

## Behavioral Laws Verified (`lap_followup_oracle.py`)

1. **`law.authorized_delegation_auto_subscribes_and_acks`**: User-authorized cross-agent delegation or continuous follow-up must create and confirm a bounded durable watch subscription immediately after dispatch.
2. **`law.meaningful_progress_blocked_and_completion_handled`**: Handles throttled meaningful progress, escalates `session_blocked`, and enforces monotonic event sequences without duplicate terminal notifications.
3. **`law.delivery_read_wakeup_distinction`**: Strictly separates `queued_unread`, `transport_delivered` (wakeup/push), and `read_acked` (only after explicit `subscription.ack` / `message.ack`).
4. **`law.verify_and_repair_resubscribe_loop`**: Requires deliverable verification on completion; failed deliverables must trigger feedback and re-subscription rather than premature closure.
5. **`law.cancel_dedup_and_bounded_watch`**: Enforces `dedupKey` coalescing, finite TTL/expiry bounds, and `subscription.cancel` cleanup on terminal closure.
6. **`law.real_agents_cli_contract`**: Runs an isolated black-box probe against the real `agents` binary (`LAP_AGENTS_BIN` or `PATH`) inside a fresh temporary `LAP_HOME` without touching `~/.agents/lap`.

## Calibration Mutants (Pre-Run Fail-Closed Gate)

Before `Scope.body` runs, Telic routes `oracle.calibrate` to `lap_followup_oracle.py` and requires all 7 mutants to be killed with strict set-partition accounting:

- `mutant.skip_auto_subscribe_on_delegation`
- `mutant.conflate_delivered_with_read_acked`
- `mutant.drop_blocked_event`
- `mutant.close_without_verification_resubscribe`
- `mutant.duplicate_subscription_leak`
- `mutant.unbounded_watch_no_expiry`
- `mutant.skip_cancel_on_close`

## Running with `telic apply`

```sh
# Durable SQLite verification (also probes `agents` in an isolated temporary LAP_HOME)
cargo run -p telic-cli -- apply examples/lap-followup-verification/telic.yaml \
  --store sqlite:/tmp/telic-lap-followup.db

# Point at a specific LAP candidate binary built by the LAP protocol repo
LAP_AGENTS_BIN=/path/to/local-agent-protocol/bin/agents \
  cargo run -p telic-cli -- apply examples/lap-followup-verification/telic.yaml \
  --store sqlite:/tmp/telic-lap-followup.db
```
