//! In-process and stdio `PluginHost` implementation for `telic-oracle`.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};

use serde_json::{Value, json};
use telic_core::CriterionVerdict;
use telic_runtime::{
    MAX_PLUGIN_MESSAGE_BYTES, PLUGIN_VERSION, PluginHost, PluginManifest, PluginOperation,
    PluginRequest, PluginResponse, RuntimeError, RuntimeResult, decode_plugin_request,
};

use crate::command_calibration::{CommandCalibrationConfig, run_command_calibration};
use crate::command_gate::{extract_candidate_payload, run_command_gate};
use crate::drivers::builtin_driver;
use crate::engine::{check_calibration_mutants, run_oracle_verification};
use crate::model::{OracleConfig, OracleDriver};

/// Default plugin implementation identity for the reference Oracle runner.
pub const ORACLE_IMPLEMENTATION_ID: &str = "telic.plugin.oracle-runner";
/// Immutable implementation revision for the reference Oracle runner.
pub const ORACLE_IMPLEMENTATION_REVISION: &str = "oracle-runner-v1";

/// In-process `PluginHost` exposing deterministic Oracle verification components.
pub struct OraclePlugin {
    implementation_id: String,
    revision: String,
    custom_drivers: BTreeMap<String, Box<dyn OracleDriver>>,
    command_calibration: Option<CommandCalibrationConfig>,
}

impl Default for OraclePlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl OraclePlugin {
    /// Construct a new Oracle plugin with the default implementation identity.
    pub fn new() -> Self {
        Self::with_implementation_id(ORACLE_IMPLEMENTATION_ID)
    }

    /// Construct a new Oracle plugin with an explicit implementation identity
    /// (useful when enforcing `independent_binding: true`).
    pub fn with_implementation_id(implementation_id: impl Into<String>) -> Self {
        Self::with_identity_and_revision(implementation_id, ORACLE_IMPLEMENTATION_REVISION)
    }

    /// Construct a new Oracle plugin with an explicit implementation identity and revision.
    pub fn with_identity_and_revision(
        implementation_id: impl Into<String>,
        revision: impl Into<String>,
    ) -> Self {
        Self {
            implementation_id: implementation_id.into(),
            revision: revision.into(),
            custom_drivers: BTreeMap::new(),
            command_calibration: None,
        }
    }

    /// Construct an Oracle plugin configured for command-gate verification and 4-state
    /// command-level mutation calibration (`telic plugin-serve command-oracle`).
    pub fn with_command_calibration(
        implementation_id: impl Into<String>,
        revision: impl Into<String>,
        config: CommandCalibrationConfig,
    ) -> Self {
        Self {
            implementation_id: implementation_id.into(),
            revision: revision.into(),
            custom_drivers: BTreeMap::new(),
            command_calibration: Some(config),
        }
    }

    /// Attach or replace command-level calibration configuration on this plugin instance.
    pub fn set_command_calibration(&mut self, config: CommandCalibrationConfig) {
        self.command_calibration = Some(config);
    }

    /// Register an additional custom `OracleDriver` on this plugin instance.
    pub fn register_driver(&mut self, driver: Box<dyn OracleDriver>) {
        self.custom_drivers
            .insert(driver.driver_id().to_owned(), driver);
    }

    /// Return the implementation revision token advertised in manifests.
    pub const fn implementation_revision() -> &'static str {
        ORACLE_IMPLEMENTATION_REVISION
    }

    fn resolve_driver(&self, driver_id: &str) -> Option<Box<dyn OracleDriver>> {
        if let Some(driver) = builtin_driver(driver_id) {
            return Some(driver);
        }
        // Custom drivers are resolved via `resolve_driver_ref`.
        let _ = self.custom_drivers.get(driver_id);
        None
    }

    fn run_with_driver(
        &self,
        driver_id: &str,
        candidate: &Value,
        config: &OracleConfig,
    ) -> RuntimeResult<Value> {
        let result = if let Some(custom) = self.custom_drivers.get(driver_id) {
            run_oracle_verification(custom.as_ref(), candidate, config)
        } else if let Some(builtin) = self.resolve_driver(driver_id) {
            run_oracle_verification(builtin.as_ref(), candidate, config)
        } else {
            let verdict = CriterionVerdict::Inconclusive {
                code: "unknown_oracle_driver".to_owned(),
                reason: format!("unknown oracle driver {driver_id:?}"),
            };
            return serde_json::to_value(verdict)
                .map_err(|err| RuntimeError::plugin_defect(err.to_string()));
        };

        serde_json::to_value(&result.verdict)
            .map_err(|err| RuntimeError::plugin_defect(err.to_string()))
    }

    fn run_calibration(&self, driver_id: &str, config: &OracleConfig) -> RuntimeResult<Value> {
        let report = if let Some(custom) = self.custom_drivers.get(driver_id) {
            check_calibration_mutants(custom.as_ref(), &custom.reference_candidate(), config)
        } else if let Some(builtin) = self.resolve_driver(driver_id) {
            check_calibration_mutants(builtin.as_ref(), &builtin.reference_candidate(), config)
        } else {
            return Err(RuntimeError::plugin_defect(format!(
                "unknown oracle driver {driver_id:?}"
            )));
        };

        serde_json::to_value(report).map_err(|err| RuntimeError::plugin_defect(err.to_string()))
    }

    fn apply_command_gate_defaults(&self, mut input: Value) -> Value {
        let Some(cfg) = &self.command_calibration else {
            return input;
        };
        if let Some(obj) = input.as_object_mut() {
            if !obj.contains_key("command") && !cfg.gate_command.is_empty() {
                obj.insert("command".to_owned(), json!(cfg.gate_command));
            }
            if !obj.contains_key("cwd")
                && extract_candidate_payload(&Value::Object(obj.clone()))
                    .and_then(|c| c.get("worktree_path").or_else(|| c.get("cwd")))
                    .is_none()
                && let Some(ref root) = cfg.repo_root
            {
                obj.insert("cwd".to_owned(), json!(root.display().to_string()));
            }
        }
        input
    }

    fn should_use_command_calibration(&self, input: &Value) -> bool {
        if self
            .command_calibration
            .as_ref()
            .is_some_and(CommandCalibrationConfig::is_configured)
        {
            return true;
        }
        if input.get("mutants_file").is_some() || input.get("mutants").is_some() {
            return true;
        }
        matches!(
            input.get("driver").and_then(Value::as_str),
            Some("oracle.command_gate" | "command_oracle" | "command-oracle")
        )
    }
}

impl PluginHost for OraclePlugin {
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        request.verify()?;
        match request {
            PluginRequest::Describe => {
                let mut components = BTreeMap::new();
                for name in [
                    "oracle.verify",
                    "oracle.verify_patch",
                    "oracle.verify_kernel",
                    "oracle.verify_command",
                    "oracle.calibrate",
                ] {
                    components.insert(
                        name.to_owned(),
                        PluginOperation {
                            implementation_revision: self.revision.clone(),
                        },
                    );
                }
                Ok(PluginResponse::Manifest {
                    manifest: PluginManifest {
                        plugin_version: PLUGIN_VERSION.to_owned(),
                        implementation_id: self.implementation_id.clone(),
                        components,
                        effects: BTreeMap::new(),
                    },
                })
            }
            PluginRequest::Call { component, input } => {
                if component == "oracle.verify_command" {
                    let effective_input = self.apply_command_gate_defaults(input);
                    let verdict = run_command_gate(&effective_input);
                    let output = serde_json::to_value(verdict)
                        .map_err(|err| RuntimeError::plugin_defect(err.to_string()))?;
                    return Ok(PluginResponse::CallResult { value: output });
                }

                if component == "oracle.calibrate" && self.should_use_command_calibration(&input) {
                    let cfg = self.command_calibration.clone().unwrap_or_default();
                    let report = run_command_calibration(&cfg, &input)?;
                    let output = serde_json::to_value(report)
                        .map_err(|err| RuntimeError::plugin_defect(err.to_string()))?;
                    return Ok(PluginResponse::CallResult { value: output });
                }

                let (default_driver, is_calibrate) = match component.as_str() {
                    "oracle.verify" => ("oracle.state_machine", false),
                    "oracle.verify_patch" => ("oracle.patch_safety", false),
                    "oracle.verify_kernel" => ("oracle.kernel_refinement", false),
                    "oracle.calibrate" => ("oracle.state_machine", true),
                    other => {
                        return Err(RuntimeError::plugin_defect(format!(
                            "oracle plugin does not implement component {other:?}"
                        )));
                    }
                };

                let driver_id = input
                    .get("driver")
                    .and_then(Value::as_str)
                    .unwrap_or(default_driver);
                let config = parse_config(&input);

                let output = if is_calibrate {
                    self.run_calibration(driver_id, &config)?
                } else {
                    let candidate = extract_candidate_payload(&input)
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    self.run_with_driver(driver_id, &candidate, &config)?
                };
                Ok(PluginResponse::CallResult { value: output })
            }
            PluginRequest::PrepareEffect { operation, .. }
            | PluginRequest::DispatchEffect { operation, .. }
            | PluginRequest::ReconcileEffect { operation, .. } => {
                Err(RuntimeError::plugin_defect(format!(
                    "oracle plugin is observational-only and does not implement effect {operation:?}"
                )))
            }
        }
    }
}

fn parse_config(input: &Value) -> OracleConfig {
    let mut config = OracleConfig::default();
    let source = input.get("config").unwrap_or(input);
    if let Some(seed) = source.get("seed").and_then(Value::as_u64) {
        config.seed = seed;
    }
    if let Some(cases) = source
        .get("cases")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
    {
        config.cases = cases;
    }
    if let Some(max_steps) = source
        .get("max_steps")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
    {
        config.max_steps = max_steps;
    }
    if let Some(min_reach) = source.get("min_reach").and_then(Value::as_array) {
        config.min_reach = min_reach
            .iter()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
    }
    if let Some(mutants) = source.get("calibration_mutants").and_then(Value::as_array) {
        config.calibration_mutants = mutants
            .iter()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
    }
    config
}

/// Serve a single Telic `telic.plugin/1` request over stdin/stdout for any [`PluginHost`].
///
/// # Errors
///
/// Returns an I/O or protocol error when reading, decoding, invoking, or writing fails.
pub fn serve_plugin_host_stdio<H: PluginHost>(
    plugin: &mut H,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    io::stdin()
        .take((MAX_PLUGIN_MESSAGE_BYTES as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_PLUGIN_MESSAGE_BYTES {
        return Err("plugin request exceeds MAX_PLUGIN_MESSAGE_BYTES".into());
    }
    let request = decode_plugin_request(&bytes)?;
    let response = plugin.invoke(request)?;
    let encoded = serde_json::to_vec(&response)?;
    io::stdout().write_all(&encoded)?;
    io::stdout().flush()?;
    Ok(())
}

/// Serve a single Telic `telic.plugin/1` request over stdin/stdout.
///
/// # Errors
///
/// Returns an I/O or protocol error when reading, decoding, invoking, or writing fails.
pub fn serve_stdio(plugin: &mut OraclePlugin) -> Result<(), Box<dyn std::error::Error>> {
    serve_plugin_host_stdio(plugin)
}
