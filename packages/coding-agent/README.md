# `telic/coding-agent@1` Package

Standard contracts for isolated coding-agent proposals (`coding_agent.propose_patch`) and
commit-gated workspace patch application (`workspace.apply_patch` with `on_scope_commit`
and queryable reconciliation).

## Vendor-Neutral CLI Presets (`telic plugin-serve cli-agent`)

`telic plugin-serve cli-agent` (an alias of `worktree-agent`) executes any external coding
CLI inside a detached Git worktree using direct `argv` execution (never `sh -c`), passing
the structured task + attempt + prior oracle counterexamples via `--prompt-mode stdin`,
`--prompt-mode file` (`{prompt_file}`), or `--prompt-mode arg` (`{prompt}`).

### Example: Antigravity (`agy`)

```yaml
bindings:
  providers:
    - provider_id: coding-agent
      implementation_id: telic.plugin.worktree-coding-agent
      revision: worktree-coding-agent-v1
      command:
        - telic
        - plugin-serve
        - cli-agent
        - --prompt-mode
        - arg
        - --exec-argv
        - agy
        - --exec-argv
        - --dangerously-skip-permissions
        - --exec-argv
        - --output-format
        - --exec-argv
        - text
        - --exec-argv
        - --print
        - --exec-argv
        - "{prompt}"
      timeout_ms: 300000
      components: [coding_agent.propose_patch]
      effects: [workspace.apply_patch]
```

### Example: Codex CLI (`codex`)

```yaml
bindings:
  providers:
    - provider_id: coding-agent
      implementation_id: telic.plugin.worktree-coding-agent
      revision: worktree-coding-agent-v1
      command:
        - telic
        - plugin-serve
        - cli-agent
        - --prompt-mode
        - stdin
        - --exec-argv
        - codex
        - --exec-argv
        - exec
        - --exec-argv
        - --full-auto
        - --exec-argv
        - "-"
      timeout_ms: 300000
      components: [coding_agent.propose_patch]
      effects: [workspace.apply_patch]
```

### Example: Claude Code (`claude`)

```yaml
bindings:
  providers:
    - provider_id: coding-agent
      implementation_id: telic.plugin.worktree-coding-agent
      revision: worktree-coding-agent-v1
      command:
        - telic
        - plugin-serve
        - cli-agent
        - --prompt-mode
        - stdin
        - --exec-argv
        - claude
        - --exec-argv
        - --print
        - --exec-argv
        - --permission-mode
        - --exec-argv
        - acceptEdits
      timeout_ms: 300000
      components: [coding_agent.propose_patch]
      effects: [workspace.apply_patch]
```
