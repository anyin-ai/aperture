# 0011. AI-native CLI with global `--json` output

Status: accepted

## Context

Aperture is built to be operated by both people and coding or AI agents — during development and verification (ADR 0003, ADR 0004) and, from M0c onward, across product commands. Today `apps/cli` (`aperture`) is human-oriented by default:

- `--json` exists only as a local flag on four `dev` subcommands introduced in spec 001 (`dev role check`, `dev verify spec`, `dev verify dependencies`, `dev verify branch`). All other commands (`dev up`, `dev down`, `dev status`, `dev logs`, `dev spec`, `dev role start`, `dev doctor`) emit prose or aligned tables only.
- Errors print plain text to stderr (`aperture: <message>`), giving callers no machine-readable error code or structured detail.
- Subprocesses invoked by the CLI (`bazel`, `docker compose`) inherit stdout directly, mixing child-tool output with `aperture`'s own output.

If agents have to scrape tables, guess which subcommands accept `--json`, or parse error prose, every new CLI command becomes fragile for automation.

## Decision

- **Global `--json` flag.** Define `--json` once on the root `Cli` parser in `clap` with `#[arg(long, global = true)]`, so every `aperture` command — both `dev` commands and every future product command — accepts `--json` before or after the subcommand. Double-dash `--json` is used rather than single-dash `-json`: POSIX and `clap` parse `-json` as clustered short flags (`-j -s -o -n`), and `--json` matches the existing flags in `AGENTS.md`, ADR 0004 and spec 001 as well as every other flag in `apps/cli`. `--json` is an invocation flag rather than a configuration key in `cli.yaml` or `APERTURE_*`, so neither humans nor nested commands inherit a sticky output mode from the environment.
- **Stdout contract.** When `--json` is set, stdout emits valid JSON and nothing else:
  - Request/response commands write a single JSON document to stdout.
  - Streaming commands (such as `aperture dev logs <service> --follow --json`) write newline-delimited JSON (**NDJSON**): one self-contained JSON object per line, flushed as each event arrives.
- **No stdout pollution.** When `--json` is set, progress messages, banners, warnings and child-process output (`docker compose`, `bazel`, `git`, test runners) never write to stdout. Subprocess stdout is routed to stderr, captured into structured fields, or suppressed so callers can pipe `aperture`'s stdout straight into a JSON parser.
- **Structured errors and stable exit codes.** Exit codes stay consistent across text and JSON modes:

  | Exit code | Meaning |
  |---|---|
  | `0` | Success |
  | `1` | Runtime or check failure |
  | `2` | CLI usage or configuration error |

  When `--json` is set, operational, configuration and CLI usage errors emit a machine-readable JSON error object on stderr with a consistent shape — `code` (stable machine identifier), `message` (human-readable summary), and optional `hint` and `details` fields — rather than prose, while leaving stdout empty (or cleanly ended on an NDJSON stream). `clap` parse failures are intercepted when `--json` is present so usage errors follow the same error shape and exit `2`. Check commands that complete and report failures (such as `dev verify` and `dev role check`) continue to emit their JSON report on stdout and exit `1`.
- **Compatibility with existing flags.** Commands from ADR 0009 and spec 001 that already support `--json` inherit the global flag instead of declaring their own, keeping their existing JSON payload shapes. Where a command also offers `--packet` (`aperture dev verify spec`), `--json` and `--packet` are mutually exclusive (`conflicts_with` in `clap`), failing with exit code `2` rather than silently letting one override the other.
- **Adopt, don't build (ADR 0000).** Built strictly on the already-adopted `clap` (`global = true`, `conflicts_with`, `try_parse`) and `serde` / `serde_json` — no custom flag parser or JSON serializer.

## Alternatives considered

- **Per-subcommand `--json` only.** Rejected: easy to omit on new commands, inconsistent about flag position and error output, and forces agents to probe which subcommands are machine-readable.
- **`--format json|text` or `-o json`.** Rejected: introduces a second spelling alongside the `--json` already named in `AGENTS.md`, ADR 0004 and spec 001, with no other structured format needed today (`--packet` renders a Markdown review packet, not a generic serialization format).
- **Single-dash `-json`.** Rejected: `clap` and POSIX treat `-json` as four short flags (`-j`, `-s`, `-o`, `-n`), which conflicts with standard CLI conventions and every other long flag in `aperture`.
- **Plain stderr errors only.** Rejected: forces agents running under `--json` to parse unstructured text to distinguish a bad flag, a configuration error, a taken port or a failing subprocess.

## Consequences

- Delivered through a dedicated spec in the normal BDD pipeline (ADR 0003, ADR 0010) after M0b (specs 000 and 001) merges, rather than expanding the scope of those bootstrap pull requests. The spec sets its risk tier (Tier 2 if it touches `dev` delivery commands under ADR 0009, Tier 1 otherwise).
- Every CLI command added from M0c onward inherits the global `--json` contract from day one: a typed JSON output (or NDJSON stream), clean stdout, structured errors and stable exit codes.
- Every subprocess launched by `apps/cli` must configure its stdio explicitly rather than inheriting stdout by default, so future commands cannot leak child output into JSON mode.
- Streaming commands define an explicit per-line NDJSON schema instead of buffering unbounded output in memory.
