//! Core data structures and driver trait for deterministic Oracle verification.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use telic_core::{CriterionVerdict, VerdictFingerprint};

/// Frozen Oracle report version domain.
pub const ORACLE_REPORT_VERSION: &str = "telic.oracle-report/1";

/// Deterministic `SplitMix64` PRNG used for reproducible history generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Create a new generator from a 64-bit seed.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Generate the next pseudo-random `u64`.
    pub const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Generate a deterministic index in `0..bound`.
    ///
    /// Returns `0` when `bound == 0`.
    pub const fn next_bounded(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation)]
        {
            (self.next_u64() % (bound as u64)) as usize
        }
    }
}

/// A formal specification law enforced by an Oracle driver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OracleLaw {
    /// Stable law identifier (used in `VerdictFingerprint.law`).
    pub id: String,
    /// Human-readable formal statement of the invariant.
    pub statement: String,
    /// Authoritative specification or reference source for this law.
    pub authority: String,
    /// Explicit assumptions or domain limits under which this law holds.
    pub limits: String,
}

/// Configuration for one seeded Oracle verification run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OracleConfig {
    /// Deterministic PRNG seed.
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// Number of independent histories to generate and check.
    #[serde(default = "default_cases")]
    pub cases: u32,
    /// Maximum steps per generated history.
    #[serde(default = "default_max_steps")]
    pub max_steps: u32,
    /// Required state tags that must be observed at least once across the suite.
    #[serde(default)]
    pub min_reach: Vec<String>,
    /// Calibration mutant IDs that MUST each be killed by at least one law.
    #[serde(default)]
    pub calibration_mutants: Vec<String>,
}

const fn default_seed() -> u64 {
    0x5445_4c49_4301
}

const fn default_cases() -> u32 {
    24
}

const fn default_max_steps() -> u32 {
    12
}

impl Default for OracleConfig {
    fn default() -> Self {
        Self {
            seed: default_seed(),
            cases: default_cases(),
            max_steps: default_max_steps(),
            min_reach: Vec::new(),
            calibration_mutants: Vec::new(),
        }
    }
}

/// One concrete step in a generated Oracle history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OracleStep {
    /// Operation name.
    pub kind: String,
    /// Canonical JSON arguments.
    pub args: Value,
}

/// A law violation observed while evaluating a history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LawViolation {
    /// Exact fingerprint preserved across delta shrinking.
    pub fingerprint: VerdictFingerprint,
    /// Human-readable diagnostic summary.
    pub diagnostics: String,
}

/// Outcome of executing one complete history against a candidate and optional mutant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEvaluation {
    /// State tags reached while executing this history.
    pub reached_states: BTreeSet<String>,
    /// First law violation encountered, if any.
    pub violation: Option<LawViolation>,
    /// Optional inconclusive reason (e.g. malformed candidate or unavailable oracle precondition).
    pub inconclusive: Option<(String, String)>,
}

/// Summary of calibration mutant survival testing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationReport {
    /// Mutants killed by at least one law (desired).
    pub killed: Vec<String>,
    /// Mutants that survived all laws (must be empty to pass calibration).
    pub survived: Vec<String>,
}

impl CalibrationReport {
    /// Returns `true` when zero calibration mutants survived.
    pub fn passed(&self) -> bool {
        self.survived.is_empty()
    }
}

/// Complete output of one Oracle verification run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OracleRunResult {
    /// Report version domain.
    pub report_version: String,
    /// Driver identifier.
    pub driver_id: String,
    /// Seed used.
    pub seed: u64,
    /// Number of cases executed before stopping or completing.
    pub cases_run: u32,
    /// Distinct state tags observed across all executed cases.
    pub reached_states: BTreeSet<String>,
    /// Law IDs checked by the driver.
    pub law_ids: Vec<String>,
    /// Resulting closed tri-state Telic `CriterionVerdict`.
    pub verdict: CriterionVerdict,
}

/// Independent Oracle driver pairing a reference model with concrete candidate execution.
pub trait OracleDriver: Send + Sync {
    /// Stable driver identifier.
    fn driver_id(&self) -> &str;

    /// Laws enforced by this driver.
    fn laws(&self) -> Vec<OracleLaw>;

    /// Deterministically generate one step for a history.
    fn generate_step(
        &self,
        rng: &mut SplitMix64,
        step_index: u32,
        history: &[OracleStep],
    ) -> OracleStep;

    /// Execute `history` against `candidate` (with optional `mutant` fault injection)
    /// and compare the concrete behavior against the driver's independent reference model.
    fn run_history(
        &self,
        candidate: &Value,
        history: &[OracleStep],
        mutant: Option<&str>,
    ) -> HistoryEvaluation;

    /// Return a known-good reference candidate used for calibration mutant testing.
    fn reference_candidate(&self) -> Value;
}
