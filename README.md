# caia

`caia` is letter `a` of `corbet-ai`: accounts and entitlements, form is data. The crate `cai-a`
holds the account declaration types, the strict loader, and the validator. Accounts are
declarations in `accounts/`; form is data on the account (`free`, `subscription`, `metered`,
`credits`), never a separate letter. Offers are derived by `caim` at runtime, never stored here.

Settings (the live account values) stay in the server repository's `configs/`; this repository
holds only the code and the declaration types plus the shipped example declarations under
`accounts/`.

## Accounts

| File | Title | Vendor | Form | Pools |
|---|---|---|---|---|
| `accounts/example-claude.toml` | Claude Code (example account) | `anthropic` | subscription | `example-claude/session` |
| `accounts/example-claude-second.toml` | Claude Code (second example account) | `anthropic` | subscription | `example-claude-second/session` |
| `accounts/example-openai.toml` | OpenAI Codex (example account) | `openai` | subscription | `example-openai/session` |
| `accounts/example-free.toml` | FreeLLMAPI pool | `freellmapi` | free | `example-free/fleet` |
| `accounts/example-google.toml` | Google plan (agy) | `google` | subscription | `example-google/gemini-models`, `example-google/claude-and-gpt` |
| `accounts/google-gateway.toml` | Google through OpenCode | `google-gateway` | subscription | `google-gateway/plan` |
| `accounts/example-local.toml` | Local GPU runtime | `local` | free | `example-local/gpu` |
| `accounts/example-metered.toml` | OpenCode Go (pay per use) | `opencode-go` | metered | `example-metered/plan` |

## Build and checks

```sh
CARGO_TARGET_DIR="$PWD/target" cargo fmt --all -- --check
CARGO_TARGET_DIR="$PWD/target" cargo clippy --all-targets --locked -- -D warnings
CARGO_TARGET_DIR="$PWD/target" cargo test --locked
bash -n .ci/cai-a-release-build.sh
```
