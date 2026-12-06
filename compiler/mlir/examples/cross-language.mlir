module {
  "telic.flow"() ({
    %input = "telic.input"() : () -> tensor<1xi8>
    %echoed = "telic.invoke"(%input) {
      definition = "echo_subflow",
      site = "invoke.echo-subflow"
    } : (tensor<1xi8>) -> tensor<1xi8>
    "telic.effect"(%echoed) {
      effect = "test.capture",
      occurrence = "primary",
      site = "effect.capture"
    } : (tensor<1xi8>) -> ()
    "telic.result"(%echoed) : (tensor<1xi8>) -> ()
  }) {sym_name = "cross_language_echo"} : () -> ()
  "telic.flow"() ({
    %input = "telic.input"() : () -> tensor<1xi8>
    %echoed = "telic.call"(%input) {
      component = "test.echo",
      site = "call.echo"
    } : (tensor<1xi8>) -> tensor<1xi8>
    "telic.result"(%echoed) : (tensor<1xi8>) -> ()
  }) {sym_name = "echo_subflow"} : () -> ()
}
