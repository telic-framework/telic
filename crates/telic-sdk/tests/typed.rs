//! Layer 2 typed authoring, execution, decoding, and optional `schemars` tests.

use std::collections::BTreeMap;
use std::env;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::json;
use telic::{
    ArtifactRecord, COMPONENT_OUTPUT_ARTIFACT_KIND, CliEngine, ComponentKey, DispatchPolicy,
    DurableEngine, EffectKey, EffectProfile, Engine, EngineClockTarget, EngineFailureCategory,
    EnginePluginTarget, EngineProcessConfig, EngineRetryDisposition, EngineStoreTarget,
    ExecutionClaimRequest, Expression, FlowBuilder, MutationKind, Operation, ReconciliationMode,
    Region, Step, TypedDurableBoundary, TypedFlowBuilder, TypedPlan, TypedPluginError,
    TypedPluginRouter, WaitSpec, decode_artifact_json, decode_result, run_typed, seal_typed,
};

const TEST_EFFECT_LEDGER_PATH_ENV: &str = "TELIC_TEST_EFFECT_LEDGER_PATH";
const REQUIRE_CONFORMANCE_ENV: &str = "TELIC_RUST_SDK_CONFORMANCE_REQUIRED";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
struct EchoPayload {
    message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
struct CancelReason {
    code: String,
}

fn process_target(executable: impl Into<String>, effect_ledger: &Path) -> EnginePluginTarget {
    EnginePluginTarget::process(EngineProcessConfig {
        executable: executable.into(),
        arguments: Vec::new(),
        environment: BTreeMap::from([(
            TEST_EFFECT_LEDGER_PATH_ENV.to_owned(),
            effect_ledger.display().to_string(),
        )]),
        working_directory: None,
        runtime_closure: BTreeMap::from([(
            "component-runtime".to_owned(),
            format!("sha256:{}", "a".repeat(64)),
        )]),
        timeout_ms: 60_000,
        message_limit: 8 * 1024 * 1024,
        closure_limit: 64 * 1024 * 1024,
    })
}

fn conformance_env<const N: usize>(test_name: &str, names: [&str; N]) -> Option<[String; N]> {
    let required = env::var(REQUIRE_CONFORMANCE_ENV).as_deref() == Ok("1");
    let mut missing = Vec::new();
    let values = names.map(|name| match env::var(name) {
        Ok(value) => Some(value),
        Err(env::VarError::NotPresent) => {
            missing.push(name);
            None
        }
        Err(error) => panic!("{name} is not valid Unicode: {error}"),
    });
    if !missing.is_empty() {
        assert!(
            !required,
            "{test_name} requires conformance environment variables: {}",
            missing.join(", ")
        );
        eprintln!("skipped {test_name}: missing {}", missing.join(", "));
        return None;
    }
    Some(values.map(|value| value.expect("missing values returned above")))
}

#[test]
#[allow(clippy::too_many_lines)]
fn typed_flow_emits_byte_identical_canonical_plan_to_layer1() {
    let profile = EffectProfile {
        mutation: MutationKind::Observational,
        dispatch: DispatchPolicy::Eager,
        reconciliation: ReconciliationMode::Queryable,
        keyed_idempotency: true,
        irreversible: false,
    };
    let layer1 = FlowBuilder::new("cross_language_echo", json!({}), json!({}))
        .component(
            "test.echo",
            json!({}),
            json!({}),
            COMPONENT_OUTPUT_ARTIFACT_KIND,
            BTreeMap::new(),
        )
        .effect_contract(
            "test.capture",
            json!({}),
            json!({}),
            profile.clone(),
            BTreeMap::new(),
        )
        .definition(
            "echo_subflow",
            json!({}),
            json!({}),
            Region {
                steps: vec![Step {
                    id: "call.echo".to_owned(),
                    operation: Operation::Call {
                        component: "test.echo".to_owned(),
                        input: Expression::Input,
                        bind: Some("echoed".to_owned()),
                    },
                }],
                result: Expression::Binding {
                    name: "echoed".to_owned(),
                },
            },
        )
        .invoke(
            "invoke.echo-subflow",
            "echo_subflow",
            Expression::Input,
            "echoed",
        )
        .effect(
            "effect.capture",
            "test.capture",
            Expression::Binding {
                name: "echoed".to_owned(),
            },
            "primary",
            Some("observed".to_owned()),
        )
        .scope(
            "scope.finalize",
            Region {
                steps: Vec::new(),
                result: Expression::Literal { value: json!(null) },
            },
            "scope_result",
        )
        .finish(Expression::Binding {
            name: "echoed".to_owned(),
        });

    let echo_key = ComponentKey::<EchoPayload, EchoPayload>::new(
        "test.echo",
        json!({}),
        json!({}),
        COMPONENT_OUTPUT_ARTIFACT_KIND,
        BTreeMap::new(),
    );
    let capture_key = EffectKey::<EchoPayload, EchoPayload>::new(
        "test.capture",
        json!({}),
        json!({}),
        profile,
        BTreeMap::new(),
    );
    let layer2 = TypedFlowBuilder::<EchoPayload, EchoPayload>::new(
        "cross_language_echo",
        json!({}),
        json!({}),
    )
    .declare_component(&echo_key)
    .declare_effect(&capture_key)
    .definition(
        "echo_subflow",
        json!({}),
        json!({}),
        Region {
            steps: vec![Step {
                id: "call.echo".to_owned(),
                operation: Operation::Call {
                    component: echo_key.id().to_owned(),
                    input: Expression::Input,
                    bind: Some("echoed".to_owned()),
                },
            }],
            result: Expression::Binding {
                name: "echoed".to_owned(),
            },
        },
    )
    .invoke(
        "invoke.echo-subflow",
        "echo_subflow",
        Expression::Input,
        "echoed",
    )
    .propose_effect(
        "effect.capture",
        &capture_key,
        Expression::Binding {
            name: "echoed".to_owned(),
        },
        "primary",
        Some("observed".to_owned()),
    )
    .0
    .scope(
        "scope.finalize",
        Region {
            steps: Vec::new(),
            result: Expression::Literal { value: json!(null) },
        },
        "scope_result",
    )
    .finish(Expression::Binding {
        name: "echoed".to_owned(),
    });

    assert_eq!(layer1, *layer2.candidate());
    let s1 = telic_core::seal_plan(layer1).expect("layer1 seals");
    let s2 = telic_core::seal_plan(layer2.candidate().clone()).expect("layer2 seals");
    assert_eq!(s1.plan_id, s2.plan_id);
}

#[test]
fn typed_plugin_router_and_artifact_decoding_enforce_types() {
    let key = ComponentKey::<EchoPayload, EchoPayload>::new(
        "example.greet",
        json!({}),
        json!({}),
        COMPONENT_OUTPUT_ARTIFACT_KIND,
        BTreeMap::new(),
    );
    let router = TypedPluginRouter::new().component(&key, |input: EchoPayload| {
        Ok(EchoPayload {
            message: format!("Hello, {}!", input.message),
        })
    });
    let ok_val = router
        .dispatch("example.greet", &json!({"message": "Ada"}))
        .expect("valid input dispatches");
    assert_eq!(ok_val, json!({"message": "Hello, Ada!"}));

    let bad_err = router
        .dispatch("example.greet", &json!({"wrong": 42}))
        .expect_err("malformed input fails closed");
    assert!(matches!(bad_err, TypedPluginError::Defect(_)));

    let payload_bytes =
        telic_core::canonical_bytes(&json!({"message": "from-artifact"})).expect("canonical bytes");
    let record = ArtifactRecord {
        reference: telic_core::artifact_ref(COMPONENT_OUTPUT_ARTIFACT_KIND, &payload_bytes)
            .expect("artifact ref"),
        bytes: payload_bytes,
    };
    let decoded: EchoPayload = decode_artifact_json(&record).expect("artifact decodes");
    assert_eq!(
        decoded,
        EchoPayload {
            message: "from-artifact".to_owned()
        }
    );
    let wrong = decode_artifact_json::<u64>(&record).expect_err("wrong target type fails");
    assert_eq!(wrong.category, EngineFailureCategory::ContractViolation);
    assert_eq!(wrong.code.as_ref(), "typed_artifact_decode_failed");
}

#[test]
#[allow(clippy::too_many_lines)]
fn rust_typed_e2e_against_real_engine() {
    let Some([engine_path, plugin_path, expected_plan_id]) = conformance_env(
        "rust_typed_e2e_against_real_engine",
        ["TELIC_BIN", "TELIC_TEST_PLUGIN", "TELIC_EXPECTED_PLAN_ID"],
    ) else {
        return;
    };
    let domain = tempfile::tempdir().expect("tempdir");
    let effect_ledger = domain.path().join("effect.sqlite3");
    let plugin = process_target(plugin_path, &effect_ledger);
    let engine = CliEngine::new(&engine_path);

    let profile = EffectProfile {
        mutation: MutationKind::Observational,
        dispatch: DispatchPolicy::Eager,
        reconciliation: ReconciliationMode::Queryable,
        keyed_idempotency: true,
        irreversible: false,
    };
    let candidate = TypedFlowBuilder::<EchoPayload, EchoPayload>::new(
        "cross_language_echo",
        json!({}),
        json!({}),
    )
    .component(
        "test.echo",
        json!({}),
        json!({}),
        COMPONENT_OUTPUT_ARTIFACT_KIND,
        BTreeMap::new(),
    )
    .effect_contract(
        "test.capture",
        json!({}),
        json!({}),
        profile,
        BTreeMap::new(),
    )
    .definition(
        "echo_subflow",
        json!({}),
        json!({}),
        Region {
            steps: vec![Step {
                id: "call.echo".to_owned(),
                operation: Operation::Call {
                    component: "test.echo".to_owned(),
                    input: Expression::Input,
                    bind: Some("echoed".to_owned()),
                },
            }],
            result: Expression::Binding {
                name: "echoed".to_owned(),
            },
        },
    )
    .invoke(
        "invoke.echo-subflow",
        "echo_subflow",
        Expression::Input,
        "echoed",
    )
    .effect(
        "effect.capture",
        "test.capture",
        Expression::Binding {
            name: "echoed".to_owned(),
        },
        "primary",
        Some("observed".to_owned()),
    )
    .scope(
        "scope.finalize",
        Region {
            steps: Vec::new(),
            result: Expression::Literal { value: json!(null) },
        },
        "scope_result",
    )
    .finish(Expression::Binding {
        name: "echoed".to_owned(),
    });

    let plan = seal_typed(&engine, &candidate).expect("typed candidate seals");
    assert_eq!(plan.plan_id(), expected_plan_id);

    let input = EchoPayload {
        message: "typed Rust E2E".to_owned(),
    };
    let result = run_typed(&engine, &plan, &input, &plugin, "run:rust-typed-e2e")
        .expect("typed run succeeds")
        .into_completed()
        .expect("typed run completes");
    assert_eq!(result.value, input);

    // Wrong output type fails closed as ContractViolation.
    let wrong_plan: TypedPlan<EchoPayload, u64> = TypedPlan::new(plan.plan().clone());
    let err = run_typed(
        &engine,
        &wrong_plan,
        &input,
        &plugin,
        "run:rust-typed-wrong-out",
    )
    .expect_err("wrong output type must fail");
    assert_eq!(err.category, EngineFailureCategory::ContractViolation);
    assert_eq!(err.code.as_ref(), "typed_result_decode_failed");
    assert_eq!(err.retry_disposition, Some(EngineRetryDisposition::Never));

    // Durable start_typed + signal_typed + cancel_typed + decode_result
    let store = EngineStoreTarget::sqlite(
        domain.path().join("domain.sqlite").display().to_string(),
        "sdk-rust-typed",
    );
    let clock = EngineClockTarget::sqlite(
        domain.path().join("clock.sqlite").display().to_string(),
        "clock:sdk-rust-typed",
        format!("sha256:{}", "7".repeat(64)),
    );
    let durable = DurableEngine::from_transport(CliEngine::new(&engine_path), store)
        .with_executor(plugin)
        .with_clock(clock);

    let clock_ref = durable
        .observe_clock("run:rust-typed-durable")
        .expect("clock issues");
    let completed = durable
        .start_typed(
            "run:rust-typed-durable",
            candidate,
            &input,
            ExecutionClaimRequest {
                owner: "driver:sdk-rust-typed".to_owned(),
                clock: clock_ref,
                ttl: 30,
            },
        )
        .expect("start_typed succeeds")
        .into_completed()
        .expect("start_typed completes");
    assert_eq!(completed.value, input);

    let wait_clock = durable
        .observe_clock("run:rust-typed-wait")
        .expect("wait clock issues");
    let wait_cand =
        TypedFlowBuilder::<EchoPayload, EchoPayload>::new("rust_typed_wait", json!({}), json!({}))
            .wait(
                "wait.sig",
                WaitSpec::Signal {
                    key: "sig:rust-typed".to_owned(),
                    consume_once: true,
                },
                Some("sig".to_owned()),
            )
            .finish(Expression::Binding {
                name: "sig".to_owned(),
            });
    let wait_boundary = durable
        .start_typed(
            "run:rust-typed-wait",
            wait_cand,
            &input,
            ExecutionClaimRequest {
                owner: "driver:sdk-rust-typed-wait".to_owned(),
                clock: wait_clock,
                ttl: 30,
            },
        )
        .expect("wait start_typed succeeds");
    let TypedDurableBoundary::Suspended { wait_id } = wait_boundary else {
        panic!("expected suspended boundary, got {wait_boundary:?}");
    };
    let act_receipt = durable
        .signal_typed(
            "act:rust-typed",
            "sig:rust-typed",
            [wait_id.clone()],
            &input,
        )
        .expect("signal_typed succeeds");
    assert_eq!(
        act_receipt.applied_wait_ids,
        std::collections::BTreeSet::from([wait_id])
    );
    let cancel_receipt = durable
        .cancel_typed(
            "cancel:rust-typed",
            "run:rust-typed-wait",
            &CancelReason {
                code: "done".to_owned(),
            },
        )
        .expect("cancel_typed succeeds");
    assert_eq!(cancel_receipt.command.run_id, "run:rust-typed-wait");

    // Verify decode_result directly on raw ExecutionResult
    let raw_outcome = engine
        .run(
            plan.plan(),
            &json!({"message": "raw-decode"}),
            &process_target(
                env::var("TELIC_TEST_PLUGIN").unwrap(),
                &domain.path().join("effect2.sqlite3"),
            ),
            "run:rust-raw-decode",
        )
        .expect("raw run succeeds")
        .into_completed()
        .expect("raw run completes");
    let decoded: EchoPayload = decode_result(&raw_outcome).expect("decode_result succeeds");
    assert_eq!(
        decoded,
        EchoPayload {
            message: "raw-decode".to_owned()
        }
    );
}

#[cfg(feature = "schemars")]
#[test]
fn schemars_derived_flow_normalizes_and_seals_through_core() {
    #[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
    struct CounterPayload {
        name: String,
        count: u64,
    }

    let schema = telic::schema_for_type::<CounterPayload>().expect("schemars derives schema");
    let obj = schema.as_object().expect("schema is object");
    assert!(!obj.contains_key("$schema"));
    assert!(!obj.contains_key("title"));
    let count_max = obj["properties"]["count"]["maximum"]
        .as_i64()
        .expect("u64 maximum is clamped to safe integer");
    assert_eq!(count_max, 9_007_199_254_740_991);

    let comp = ComponentKey::<CounterPayload, CounterPayload>::derived(
        "test.counter",
        COMPONENT_OUTPUT_ARTIFACT_KIND,
        BTreeMap::new(),
    )
    .expect("component key derives");
    let (flow, binding) = TypedFlowBuilder::<CounterPayload, CounterPayload>::derived("counter")
        .expect("flow derives")
        .declare_component(&comp)
        .call_component("call.counter", &comp, Expression::Input, "out");
    let candidate = flow.finish(binding.expr());
    let sealed =
        telic_core::seal_plan(candidate.candidate().clone()).expect("derived Plan seals cleanly");
    assert!(sealed.plan_id.starts_with("sha256:"));
}
