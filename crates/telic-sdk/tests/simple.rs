//! Tests for the Rust Layer 3 ergonomic facade (`SimpleFlow`, `LocalApp`, and effect presets).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::json;
use telic::{
    COMPONENT_OUTPUT_ARTIFACT_KIND, Expression, FlowBuilder, LocalApp, SimpleEffectOutcome,
    SimpleFlow, SimpleReconcileOutcome, effect_on_commit,
};
use telic_core::seal_plan;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Order {
    item: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Quote {
    item: String,
    total_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ChargeReceipt {
    charge_id: String,
    total_cents: i64,
}

#[test]
fn simple_flow_seals_to_same_plan_id_as_layer1() {
    let layer1 = FlowBuilder::new(
        "checkout",
        json!({"type": "object"}),
        json!({"type": "object"}),
    )
    .component(
        "pricing.quote",
        json!({"type": "object"}),
        json!({"type": "object"}),
        COMPONENT_OUTPUT_ARTIFACT_KIND,
        BTreeMap::new(),
    )
    .effect_contract(
        "billing.charge",
        json!({"type": "object"}),
        json!({"type": "object"}),
        effect_on_commit(),
        BTreeMap::new(),
    )
    .call("step.quote", "pricing.quote", Expression::Input, "quote")
    .effect(
        "step.charge",
        "billing.charge",
        Expression::Binding {
            name: "quote".to_owned(),
        },
        "primary",
        None,
    )
    .finish(Expression::Binding {
        name: "quote".to_owned(),
    });

    let mut flow = SimpleFlow::<Order, Quote>::new("checkout");
    let quote = flow.call::<Order, Quote>("step.quote", "pricing.quote", flow.input(), "quote");
    flow.effect::<Quote, ChargeReceipt>(
        "step.charge",
        "billing.charge",
        effect_on_commit(),
        quote.expr(),
        "primary",
    );
    let layer3 = flow.finish_binding(&quote);

    let plan1 = seal_plan(layer1).expect("seal layer1");
    let plan3 = seal_plan(layer3.candidate().clone()).expect("seal layer3");
    assert_eq!(plan3.plan_id, plan1.plan_id);
}

#[test]
fn local_app_runs_in_process_and_reconciles_unknown_without_double_charge() {
    let mut flow = SimpleFlow::<Order, Quote>::new("checkout");
    let quote = flow.call::<Order, Quote>("step.quote", "pricing.quote", flow.input(), "quote");
    flow.effect::<Quote, ChargeReceipt>(
        "step.charge",
        "billing.charge",
        effect_on_commit(),
        quote.expr(),
        "primary",
    );
    let candidate = flow.finish_binding(&quote);

    let ledger: Arc<Mutex<BTreeMap<String, ChargeReceipt>>> = Arc::new(Mutex::new(BTreeMap::new()));
    let reconciliations: Arc<Mutex<u32>> = Arc::new(Mutex::new(0));
    let mut drop_once = true;

    let exec_ledger = Arc::clone(&ledger);
    let rec_ledger = Arc::clone(&ledger);
    let rec_count = Arc::clone(&reconciliations);

    let app = LocalApp::new()
        .component::<Order, Quote, _>("pricing.quote", |order| {
            Ok(Quote {
                item: order.item,
                total_cents: 4900,
            })
        })
        .effect::<Quote, ChargeReceipt, _, _>(
            "billing.charge",
            move |quote_val, intent_id| {
                let mut guard = exec_ledger.lock().expect("lock");
                let receipt = guard
                    .entry(intent_id.to_owned())
                    .or_insert_with(|| ChargeReceipt {
                        charge_id: "ch_rs_1".to_owned(),
                        total_cents: quote_val.total_cents,
                    })
                    .clone();
                if drop_once {
                    drop_once = false;
                    return Ok(SimpleEffectOutcome::Unknown);
                }
                Ok(SimpleEffectOutcome::Applied(receipt))
            },
            move |_quote_val, intent_id| {
                *rec_count.lock().expect("lock") += 1;
                let guard = rec_ledger.lock().expect("lock");
                if let Some(receipt) = guard.get(intent_id) {
                    Ok(SimpleReconcileOutcome::ResolvedApplied(receipt.clone()))
                } else {
                    Ok(SimpleReconcileOutcome::ResolvedNotApplied)
                }
            },
        );

    let out = app
        .run(
            &candidate,
            &Order {
                item: "pro-plan".to_owned(),
            },
            "run:rust-local-app",
        )
        .expect("run local app");
    assert_eq!(
        out,
        Quote {
            item: "pro-plan".to_owned(),
            total_cents: 4900
        }
    );
    assert_eq!(ledger.lock().expect("lock").len(), 1);
    assert_eq!(*reconciliations.lock().expect("lock"), 1);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct AttemptContext {
    attempt: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PatchProposal {
    attempt: u32,
    patch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CriterionEnvelope {
    candidate: PatchProposal,
    attempt: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct EmptyInput {}

#[test]
fn verified_scope_aborts_failed_attempt_with_zero_mutations_and_converges() {
    let mut flow = SimpleFlow::<EmptyInput, PatchProposal>::new("verified_release");
    let verified = flow.verified_scope::<PatchProposal, _, _>(
        "scope.verify",
        Some(3),
        Some("attempt_ctx".to_owned()),
        false,
        |s| {
            s.call(
                "step.propose",
                "agent.propose",
                Expression::Binding {
                    name: "attempt_ctx".to_owned(),
                },
                "proposal",
            )
            .effect(
                "step.publish",
                "release.publish",
                effect_on_commit(),
                Expression::Binding {
                    name: "proposal".to_owned(),
                },
                "primary",
            )
            .result(Expression::Binding {
                name: "proposal".to_owned(),
            })
        },
        |c| {
            c.call("step.check", "verifier.check", Expression::Input, "verdict")
                .result(Expression::Binding {
                    name: "verdict".to_owned(),
                })
        },
        "verified",
    );
    let candidate = flow.finish_binding(&verified);

    let published = Arc::new(Mutex::new(0_u32));
    let pub_exec = Arc::clone(&published);

    let app = LocalApp::new()
        .component::<AttemptContext, PatchProposal, _>("agent.propose", |ctx| {
            Ok(PatchProposal {
                attempt: ctx.attempt,
                patch: if ctx.attempt >= 2 {
                    "clean".to_owned()
                } else {
                    "flawed".to_owned()
                },
            })
        })
        .component::<CriterionEnvelope, serde_json::Value, _>("verifier.check", |env| {
            let proposal = env.candidate;
            if proposal.patch == "clean" {
                Ok(json!({ "status": "satisfied", "evidence": { "checked": true } }))
            } else {
                Ok(json!({
                    "status": "violated",
                    "fingerprint": { "law": "quality", "checkpoint": "check", "code": "flawed_patch" },
                    "counterexample": proposal
                }))
            }
        })
        .effect::<PatchProposal, PatchProposal, _, _>(
            "release.publish",
            move |proposal, _| {
                *pub_exec.lock().expect("lock") += 1;
                Ok(SimpleEffectOutcome::Applied(proposal))
            },
            |proposal, _| Ok(SimpleReconcileOutcome::ResolvedApplied(proposal)),
        );

    let out = app
        .run(&candidate, &EmptyInput {}, "run:rust-verified-scope")
        .expect("verified scope run");
    assert_eq!(
        out,
        PatchProposal {
            attempt: 2,
            patch: "clean".to_owned()
        }
    );
    assert_eq!(*published.lock().expect("lock"), 1);
}
