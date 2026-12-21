# caia

`caia` is letter `a` of `corbet-ai`: accounts and entitlements, form is data. The crate `caia`
holds the account declaration types, the strict loader, and the validator. Accounts are
declarations in `accounts/`; form is data on the account (`free`, `subscription`, `metered`,
`credits`), never a separate letter. Offers are derived by `caim` at runtime, never stored here.

Settings (the live account values) stay in the server repository's `configs/`; this repository
holds only the code and the declaration types plus the shipped example declarations under
`accounts/`.

Zones are
[`caiz`](https://git.corbet.ch/corbet-ai/caiz)'s; meter kinds and observer settings are
[`caio`](https://git.corbet.ch/corbet-ai/caio)'s.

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

## Commands

The `caia` binary is read-only: it never observes quotas, never reserves slots, and never writes
state. It only loads account declarations, prints them, and validates them.

Global flags (accepted before or after the subcommand name):

| Flag | Default | Meaning |
|---|---|---|
| `--accounts DIR` | `accounts` | Directory of account declarations (`<account>.toml` files). |
| `--vendors DIR` | _(unset)_ | Directory of vendor declarations, for vendor cross-checks in `check`. |

### `caia check [--json]`

Validate the accounts with the crate validator. With `--vendors`, vendor access/model sets are
built from each `*.toml` file in that directory (the file stem is the vendor name) and the
account cross-checks run against them. Without `--vendors`, only the vendor-independent rules
run (unique pool ids, reserve/capacity/max-age/shared_with/floor-percent checks), and a note
line on stderr says vendor cross-checks were skipped.

Exit `0` when every account is valid, `1` with one `account <name>: ...` line per error on
stderr otherwise. `--json` prints `{"accounts": <count>, "errors": [...]}` to stdout and still
exits `1` on errors.

### `caia list [--json]`

Print one row per account, sorted by account name: `name vendor form zones pools
enabled_access` (space-separated, header line first; an empty list value prints as `-`).
`--json` prints a JSON array of objects with keys `name`, `title`, `vendor`, `form`, `zones`,
`pools` (pool ids), `enabled_access`, and `review_only`. Exit `0`.

`--help` works on both subcommands; unknown flags error via `clap` (exit `2`).

## Build and checks

```sh
CARGO_TARGET_DIR="$PWD/target" cargo fmt --all -- --check
CARGO_TARGET_DIR="$PWD/target" cargo clippy --all-targets --locked -- -D warnings
CARGO_TARGET_DIR="$PWD/target" cargo test --locked
bash -n .ci/caia-release-build.sh
CARGO_TARGET_DIR="$PWD/target" cargo run --locked --quiet -- check --accounts accounts
CARGO_TARGET_DIR="$PWD/target" cargo run --locked --quiet -- list --accounts accounts
```
