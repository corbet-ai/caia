# caia

`caia` is letter `a` of `corbet-ai`: accounts and entitlements, form is data. The crate `caia`
holds the account declaration types, the loader and the validator, for everybody who reads an
account file (`caim` has none of its own). Accounts are
declarations in `accounts/`; form is data on the account (`free`, `subscription`, `metered`,
`credits`), never a separate letter. Offers are derived by `caim` at runtime, never stored here.

Settings (the live account values) stay in the server repository's `configs/`; this repository
holds only the code and the declaration types plus the shipped example declarations under
`accounts/`.

Zones are
[`caiz`](https://git.corbet.ch/corbet-ai/caiz)'s; meter kinds and observer settings are
[`caio`](https://git.corbet.ch/corbet-ai/caio)'s; the argv-template rules are
[`caiv`](https://git.corbet.ch/corbet-ai/caiv)'s.

`load_accounts` passes over a field it does not know with a notice, so that an added one holds no
reader up; one about zones, prices or rights refuses the file. `load_accounts_strict`, which the
commands here use, refuses every unknown field: for whoever keeps the files it is a mistake.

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

## Keys

An account may name its key with `key_id`, an id of
[`caik`](https://git.corbet.ch/corbet-ai/caik)'s registry, which says where the
secret lies (a variable, a file, an entry). `caia` holds and prints no secret: a
`key_id` that looks like one is refused, and parse errors never print the text.

## Dates and sources

Reset times and plan sizes age. An account or a pool says when and where they were
read: `as_of = "YYYY-MM-DD"` and `source` (an address or a command); a pool with
neither takes the account's. `check` names what lacks either as a notice, not an
error. Nothing is dated that was not read there.

## Who an account serves

`serves = ["ada@git.example.org", "git.example.org/acme"]` lists persons
`<login>@<forge host>` (a bot's login ends in `[bot]`) and organisations
`<forge host>/<org>`, in lower case. The
account serves a job whose requester, or the organisation of whose repository, is
listed. Once a job names its requester, an account without `serves` is not
offered; `check` notes each such account. It is a right: a reader that does not
know it must refuse the file.

## Switched off

`off = { since = "YYYY-MM-DD", reason = "..." }` switches an account off: it is
never offered by itself, not even when it is the only one; a job may still name
it. A reader that does not know `off` must not offer the account either, so it
refuses the file. `list` marks such an account.

## Commands

The `caia` binary is read-only: it never observes quotas, never reserves slots, and never writes
state. It only loads account declarations, prints them, and validates them.

Global flags (accepted before or after the subcommand name):

| Flag | Default | Meaning |
|---|---|---|
| `--accounts DIR` | `accounts` | Directory of account declarations (`<account>.toml` files). |
| `--vendors DIR` | _(unset)_ | Directory of vendor declarations, for vendor cross-checks in `check`. |
| `--keys FILE` | _(unset)_ | [`caik`](https://git.corbet.ch/corbet-ai/caik) key registry; `check` requires every `key_id` to be in it. |

### `caia check [--json]`

Validate the accounts with the crate validator. With `--vendors`, vendor access/model sets are
read by `caiv` (a vendor file it refuses exits `2`; the file stem is the vendor name) and the
account cross-checks run against them. Without `--vendors`, only the vendor-independent rules
run (unique pool ids, reserve/capacity/max-age/shared_with/floor-percent checks), and a note
line on stderr says vendor cross-checks were skipped.

Exit `0` when every account is valid, `1` with one error per line on
stderr otherwise. `--json` prints `{"accounts": <count>, "errors": [...]}` (with `"notices": [...]` when there are any) to stdout and still
exits `1` on errors. This holds too when a declaration (account, vendor file or key
registry) cannot be read or parsed: `errors` then holds that reason and `accounts` is
`null`. Without `--json` such a failure exits `2`. Wrong usage always exits `2`.

### `caia list [--json]`

Print one row per account, sorted by account name: `name vendor form zones pools
enabled_access` (space-separated, header line first; an empty list value prints as `-`).
`--json` prints a JSON array of objects with keys `name`, `title`, `vendor`, `form`, `zones`,
`pools` (pool ids), `enabled_access`, `review_only`, and `key_id`, `serves` and `off` where declared. Exit `0`.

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

## Licence

LGPL-3.0-only WITH LGPL-3.0-linking-exception. See `LICENSE` and
`LICENSES/`.
