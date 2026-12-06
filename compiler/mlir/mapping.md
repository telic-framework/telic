# Experimental Operation Mapping

| MLIR operation | Frozen IR target |
| --- | --- |
| `telic.flow` | one `Definition` and its `Region` |
| `telic.input` | `Expression::Input` |
| `telic.call` | `Operation::Call` |
| `telic.invoke` | `Operation::Invoke` |
| `telic.effect` | `Operation::Effect` |
| `telic.result` | `Region.result` |

Attributes such as `site`, `component`, `definition`, `effect`, and `occurrence`
carry stable semantic identities. MLIR SSA names and block labels are
compiler-local and do not enter canonical plan identity.
