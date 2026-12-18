//! Declarative manifest, package, compiled artifact, and apply-report types.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use telic_core::{
    ComponentContract, ConvergenceSpec, CulminationWitness, EffectContract, Expression, SealedPlan,
    WaitSpec,
};
use telic_runtime::ExecutionBinding;

/// Frozen manifest format version domain.
pub const MANIFEST_VERSION: &str = "telic.manifest/1";
/// Frozen reusable package format version domain.
pub const PACKAGE_VERSION: &str = "telic.package/1";
/// Frozen apply-report format version domain.
pub const APPLY_REPORT_VERSION: &str = "telic.apply-report/1";
/// Frozen compiled-manifest format version domain.
pub const COMPILED_MANIFEST_VERSION: &str = "telic.compiled-manifest/1";

/// Universal 4-section Telic declarative manifest (`telic.manifest/1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Must be `"telic.manifest/1"`.
    pub manifest_version: String,
    /// Human-readable plan name (valid Telic semantic ID).
    pub name: String,
    /// Imported package identifiers (e.g. `"telic/oracle@1"`).
    #[serde(default)]
    pub imports: Vec<String>,
    /// Declarative flow definition section.
    pub flow: ManifestFlow,
    /// Provider binding section.
    #[serde(default)]
    pub bindings: ManifestBindings,
    /// Execution, calibration, and coverage policy section.
    #[serde(default)]
    pub policy: ManifestPolicy,
}

/// Flow section of a declarative manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestFlow {
    /// Entry definition ID.
    pub entry: String,
    /// Local component contracts.
    #[serde(default)]
    pub components: Vec<ComponentContract>,
    /// Local effect contracts.
    #[serde(default)]
    pub effects: Vec<EffectContract>,
    /// Local definitions (supporting inline Scope criteria).
    pub definitions: Vec<ManifestDefinition>,
    /// Non-semantic author metadata.
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

/// A named flow definition in a manifest or package (may contain inline Scope criteria).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestDefinition {
    /// Stable logical definition ID.
    pub id: String,
    /// Input JSON Schema.
    pub input_schema: Value,
    /// Output JSON Schema.
    pub output_schema: Value,
    /// Structured body.
    pub body: ManifestRegion,
}

/// Structured sequence of manifest steps with an explicit result expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestRegion {
    /// Ordered semantic operations.
    pub steps: Vec<ManifestStep>,
    /// Region result expression.
    pub result: Expression,
}

/// A stable operation site in a manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifestStep {
    /// Stable source-assigned site ID (preserved 1:1 into sealed IR).
    pub id: String,
    /// Operation at the site.
    #[serde(flatten)]
    pub operation: ManifestOperation,
}

/// Manifest operation AST supporting inline Scope criteria before deterministic lifting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ManifestOperation {
    /// Call an abstract component.
    Call {
        /// Component contract ID.
        component: String,
        /// Typed input expression.
        input: Expression,
        /// Optional result binding.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bind: Option<String>,
    },
    /// Invoke another definition in the same immutable Plan.
    Invoke {
        /// Referenced definition ID.
        definition: String,
        /// Typed invocation input expression.
        input: Expression,
        /// Optional result binding.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bind: Option<String>,
    },
    /// Durably suspend.
    Wait {
        /// Wait description.
        wait: WaitSpec,
        /// Optional local binding.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bind: Option<String>,
    },
    /// Propose an abstract external effect.
    Effect {
        /// Effect contract ID.
        effect: String,
        /// Typed argument expression.
        input: Expression,
        /// Intentional occurrence key.
        occurrence: String,
        /// Optional result binding.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bind: Option<String>,
    },
    /// Execute a nested scope with optional convergence and reference or inline criterion.
    Scope {
        /// Nested body.
        body: Box<ManifestRegion>,
        /// Optional bounded multi-attempt convergence policy.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        convergence: Option<ConvergenceSpec>,
        /// Optional culmination criterion (reference or inline).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        criterion: Option<ManifestScopeCriterion>,
        /// Optional result binding.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bind: Option<String>,
    },
}

/// Either a reference to a named criterion definition or an inline criterion lifted to `<site_id>.criterion`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ManifestScopeCriterion {
    /// Reference to an existing definition ID.
    Reference {
        /// Referenced definition ID.
        definition: String,
        /// Require disjoint provider and implementation bindings.
        #[serde(default)]
        independent_binding: bool,
    },
    /// Inline criterion lifted deterministically into `<scope_site_id>.criterion`.
    Inline {
        /// Criterion steps.
        steps: Vec<ManifestStep>,
        /// Criterion result expression (must evaluate to a `CriterionVerdict`).
        result: Expression,
        /// Require disjoint provider and implementation bindings.
        #[serde(default)]
        independent_binding: bool,
        /// Optional explicit input schema (defaults to open object schema).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input_schema: Option<Value>,
        /// Optional explicit output schema (defaults to open object schema).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output_schema: Option<Value>,
    },
}

/// Bindings section of a declarative manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestBindings {
    /// Concrete providers admitted into the composition graph.
    #[serde(default)]
    pub providers: Vec<ManifestProvider>,
}

/// One concrete provider binding declared in a manifest or package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestProvider {
    /// Stable provider identity inside this binding context.
    pub provider_id: String,
    /// Concrete implementation identity.
    pub implementation_id: String,
    /// Immutable implementation revision.
    pub revision: String,
    /// Optional built-in runtime provider kind used by `telic apply` (e.g. `"oracle"`, `"coding_agent"`, `"self_hosting"`, `"state_machine"`).
    /// Mutually exclusive with `command`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    /// Optional external subprocess argv speaking `telic.plugin/1` over canonical JSON stdin/stdout.
    /// Mutually exclusive with `builtin`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub command: Vec<String>,
    /// Optional working directory for external subprocess execution (relative paths resolve against the manifest directory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Optional extra environment variables passed to the external subprocess.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Optional per-request timeout in milliseconds for external subprocess calls (defaults to `60_000`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// Component operation IDs provided by this provider.
    #[serde(default)]
    pub components: Vec<String>,
    /// Effect operation IDs provided by this provider.
    #[serde(default)]
    pub effects: Vec<String>,
    /// Whether advertised effects can reconcile ambiguity.
    #[serde(default = "default_true")]
    pub can_reconcile: bool,
    /// Exact provider properties matched against contract requirements.
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
}

const fn default_true() -> bool {
    true
}

/// A calibration mutant specification (either a bare mutant ID or a detailed entry).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CalibrationMutantSpec {
    /// Bare mutant identifier string (for example `"mutant.skip_underflow_guard"`).
    Id(String),
    /// Structured mutant entry with an identifier and optional description.
    Detailed {
        /// Stable mutant identifier.
        id: String,
        /// Optional human-readable description of the injected fault.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
}

impl CalibrationMutantSpec {
    /// Return the mutant identifier string.
    pub fn id(&self) -> &str {
        match self {
            Self::Id(id) | Self::Detailed { id, .. } => id.as_str(),
        }
    }
}

/// Alias for [`CalibrationMutantSpec`].
pub type MutantSpec = CalibrationMutantSpec;

/// One driver-scoped pre-flight calibration suite in [`ManifestPolicy`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationSuiteSpec {
    /// Oracle driver ID to calibrate (for example `"oracle.state_machine"`).
    pub oracle_driver: String,
    /// Optional minimum required mutant kill rate in `0.0..=1.0` (defaults to `1.0`, i.e. 100%).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_kill_rate: Option<f64>,
    /// Mutants evaluated against `oracle_driver` before executing the main Run.
    pub mutants: Vec<CalibrationMutantSpec>,
}

/// Policy section governing execution mode, oracle calibration, and state coverage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestPolicy {
    /// Execution mode: `"embedded"` (default) or `"durable"`.
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Optional durable store target (`"memory"` or `"sqlite:<path>"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
    /// Optional Oracle driver ID used for pre-run calibration mutant checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oracle_driver: Option<String>,
    /// Deterministic PRNG seed for calibration and default oracle config.
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// Number of oracle histories for calibration.
    #[serde(default = "default_cases")]
    pub cases: u32,
    /// Maximum steps per oracle history.
    #[serde(default = "default_max_steps")]
    pub max_steps: u32,
    /// Required state tags that must be reached by the run's oracle evidence.
    #[serde(default)]
    pub min_reach: Vec<String>,
    /// Calibration mutants that must all be killed before the main run executes.
    #[serde(default)]
    pub calibration_mutants: Vec<String>,
    /// Optional multi-driver calibration suites evaluated before the main run executes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calibration_suites: Vec<CalibrationSuiteSpec>,
}

fn default_mode() -> String {
    "embedded".to_owned()
}

const fn default_seed() -> u64 {
    42
}

const fn default_cases() -> u32 {
    32
}

const fn default_max_steps() -> u32 {
    12
}

impl Default for ManifestPolicy {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            store: None,
            oracle_driver: None,
            seed: default_seed(),
            cases: default_cases(),
            max_steps: default_max_steps(),
            min_reach: Vec::new(),
            calibration_mutants: Vec::new(),
            calibration_suites: Vec::new(),
        }
    }
}

/// Reusable package manifest (`telic.package/1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageManifest {
    /// Must be `"telic.package/1"`.
    pub package_version: String,
    /// Stable package identifier (e.g. `"telic/oracle@1"`).
    pub package_id: String,
    /// Exported contracts, definitions, and default providers.
    pub exports: PackageExports,
}

/// Exported items from a `telic.package/1` package.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageExports {
    /// Exported component contracts.
    #[serde(default)]
    pub components: Vec<ComponentContract>,
    /// Exported effect contracts.
    #[serde(default)]
    pub effects: Vec<EffectContract>,
    /// Exported definitions.
    #[serde(default)]
    pub definitions: Vec<ManifestDefinition>,
    /// Default providers for exported operations.
    #[serde(default)]
    pub default_providers: Vec<ManifestProvider>,
}

/// Output of `compile_manifest`: sealed plan + admitted execution binding + policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompiledManifest {
    /// Compiled manifest format version.
    pub compiled_version: String,
    /// Content-addressed sealed plan identity.
    pub plan_id: String,
    /// Immutable sealed `telic.ir/1` plan.
    pub sealed_plan: SealedPlan,
    /// Admitted multi-provider execution binding.
    pub binding: ExecutionBinding,
    /// Content-addressed artifact ID / digest of `binding`.
    pub binding_digest: String,
    /// Resolved package imports.
    pub imports: Vec<String>,
    /// Execution and verification policy.
    pub policy: ManifestPolicy,
    /// Mapping from `provider_id` to built-in provider kind for `apply_manifest`.
    #[serde(default)]
    pub provider_builtins: BTreeMap<String, String>,
    /// Mapping from `provider_id` to resolved external subprocess execution specs.
    #[serde(default)]
    pub provider_execs: BTreeMap<String, SubprocessProviderSpec>,
}

impl CompiledManifest {
    /// Merge workspace-level environment variables as defaults under every external
    /// subprocess provider's explicit `env` map (provider-specific keys take precedence).
    pub fn apply_workspace_env(&mut self, workspace_env: &BTreeMap<String, String>) {
        if workspace_env.is_empty() {
            return;
        }
        for spec in self.provider_execs.values_mut() {
            for (key, val) in workspace_env {
                spec.env.entry(key.clone()).or_insert_with(|| val.clone());
            }
        }
    }
}

/// Resolved external subprocess specification for a `telic.plugin/1` provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubprocessProviderSpec {
    /// Executable and arguments (`argv[0]` followed by arguments).
    pub command: Vec<String>,
    /// Resolved working directory, if specified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Extra environment variables merged into the child process environment.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Per-invocation timeout in milliseconds.
    pub timeout_ms: u64,
}

/// Runtime options passed to `apply_manifest`.
#[derive(Debug, Clone, Default)]
pub struct ApplyOptions {
    /// Run input JSON value.
    pub input: Value,
    /// Optional store override (`"memory"` or `"sqlite:<path>"`), enabling durable mode.
    pub store_override: Option<String>,
    /// Optional explicit run ID (defaults to a deterministic run ID derived from plan name).
    pub run_id: Option<String>,
}

/// Structured JSON report returned by `apply_manifest` (`telic.apply-report/1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyReport {
    /// Must be `"telic.apply-report/1"`.
    pub report_version: String,
    /// Sealed plan identity.
    pub plan_id: String,
    /// Executed run identity.
    pub run_id: String,
    /// Outcome status: `"completed"`, `"calibration_failed"`, `"min_reach_failed"`, `"inconclusive"`, or `"failed"`.
    pub outcome: String,
    /// Calibration mutants killed before the main run.
    pub calibration_mutants_killed: Vec<String>,
    /// Calibration mutants that survived (non-empty causes fail-closed exit).
    pub calibration_mutants_survived: Vec<String>,
    /// State tags observed in the run's criterion evidence.
    pub reached_states: Vec<String>,
    /// Number of scope convergence attempts executed.
    pub attempts: u32,
    /// Verified `CulminationWitness` when a criterion-guarded scope committed.
    #[serde(default)]
    pub witness: Option<CulminationWitness>,
    /// Terminal flow result value when completed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Optional diagnostic error message when outcome is not `"completed"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Optional decoded terminal diagnostic artifact payload (for example the final
    /// `CriterionVerdict` on `CulminationUnconverged`/`CulminationInconclusive` or the
    /// declared failure detail on `DeclaredFailure`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic_artifact: Option<Value>,
}

impl ApplyReport {
    /// Returns `true` iff calibration passed, the run completed, and `min_reach` passed.
    pub fn is_success(&self) -> bool {
        self.outcome == "completed"
    }
}
