# Telic MCP Agent Adapter

`telic-agent-mcp` adapts official MCP client tool calls into `telic-agent`
`ToolRequest`/`ToolResponse` contracts.

```sh
cargo add telic-agent-mcp
```

Pass an initialized official `rmcp::Peer<RoleClient>` and an immutable binding
identity to `McpToolAdapter`. Tool arguments map exactly, text and structured
JSON are retained. MCP Resource links and embedded Resource content fail with
`RecoveryRequired` until an application Resource adapter resolves and seals
them as verified Telic `ResourceHandle` blocks; opaque URI blocks are not part
of the current Agent content union.

The adapter intentionally does not select context, invoke a model, authorize a
tool, drive MCP elicitation rounds, or decide the next Agent Loop step.
