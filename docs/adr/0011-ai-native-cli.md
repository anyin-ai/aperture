# 0011. AI-native CLI architecture and contract

Status: accepted

## Context

Aperture is operated by both people and coding or AI agents — during local development and verification (ADR 0003, ADR 0004, ADR 0009) and, from M0c onward, across customer-facing product commands. Today `apps/cli` (`aperture`) is human-oriented and incomplete for automation:

- On `main`, `apps/cli` exposes `dev up`, `dev down`, `dev status` and `dev logs`. It calls `Cli::parse()`, writes plain-text errors to stderr (`aperture: <message>`), lets child processes (`bazel`, `docker compose`) inherit stdout directly, writes `deploy/config/.env` silently during `dev up`, and removes containers in `dev down` with no dry-run or confirmation.
- PR #25 (`spec 001`, delivery tooling) adds local `--json` flags on four `dev` commands (`dev role check`, `dev verify spec`, `dev verify dependencies`, `dev verify branch`). It still calls `Cli::parse()` without intercepting parse failures into JSON, and on `dev verify spec` passing both `--json` and `--packet` currently lets `--packet` win silently.
- Neither `main` nor PR #25 defines schema discovery, envelope versioning, context-budget controls, consent and dry-run rules, headless authentication, or a single contract shared across CLI, MCP and agent documentation.

Before M0c adds product commands, `aperture` needs one architectural contract. Leading CLIs have converged on treating agents as first-class callers rather than bolting on separate wrappers: Cloudflare's `cf` CLI replaces ad-hoc help scraping with a deterministic three-command discovery triad (`cf cli search`, `cf schema`, `cf docs search`) generated from typed schemas. Establishing this contract now avoids retrofitting every future command and prevents CLI, MCP and skill docs from drifting apart.

## Decision

### 1. One contract, multiple faces

`apps/cli` owns one typed command and schema contract — its `clap` command tree, `serde` / `schemars` request and response types, and generated OpenAPI clients for product commands — and projects that contract onto three thin surfaces with no duplicated domain logic:

- **CLI (`aperture`):** concise human output by default; deterministic `--json` and NDJSON for scripts and agents.
- **MCP (`aperture mcp`, Phase 2):** a thin `rmcp` adapter exposing the same typed operations and `schemars` definitions, avoiding parallel business logic or an MCP abstraction tax.
- **Agent documentation (`SKILL.md` and `aperture schema`):** generated from the same `clap` + `schemars` contract so agent instructions stay synchronized with the binary.

### 2. Global `--json`, streaming NDJSON, and stdout hygiene

- **Single machine-output switch.** Define `--json` once on the root `Cli` parser with `#[arg(long, global = true)]`, accepted before or after any subcommand across both `dev` and product commands. Existing spec 001 commands inherit the global flag, keep their existing payload fields, and gain additive `schema_version: 1` (superseding any spec 001 exact-shape scenario per ADR 0009 if needed).
- **Versioned envelopes.** Request/response commands write a single JSON document to stdout with a top-level integer `schema_version` (`1` initially). Streaming commands (such as `aperture dev logs <service> --follow --json` and future probe-run watchers) emit newline-delimited JSON (**NDJSON**): one self-contained JSON object per line with `"schema_version": 1`, flushed as each event arrives.
- **Zero stdout pollution.** Under `--json`, progress lines, banners, deprecation warnings and child-process output (`bazel`, `docker compose`, `git`, test runners) never write to stdout. Every subprocess spawned by `apps/cli` configures `Stdio` explicitly — routing child stdout to stderr, capturing it into structured fields, or suppressing it.
- **Keep metadata inside stdout JSON.** Pagination cursors and truncation metadata live inside the stdout JSON document, never on stderr. Putting machine-required metadata on stderr breaks `2>&1` captures and drops cursors when only stdout is read.
- **Diagnostics command.** `aperture doctor --json` reports structured local environment and stack health checks under the same envelope, exiting `0` when healthy and `1` when checks fail.
- **Golden JSON contract tests.** Every command's success payload and error envelope is guarded by golden JSON contract tests in CI.

### 3. Deterministic discovery triad

Modelled on Cloudflare `cf`'s three-command discovery triad, `aperture` provides deterministic, offline-capable command discovery without embedding an LLM inside the CLI:

| Command | Purpose |
|---|---|
| `aperture cli search "<task>"` | Searches a local index of `clap` metadata plus a curated keyword sidecar; returns at most 5 `{command, summary}` matches and excludes hidden commands. |
| `aperture schema <cmd>` / `--list` | Emits on-demand JSON Schema for arguments, flags, structured input payloads (with input skeletons in Phase 2) and output envelopes so agents fetch only the command contract they need. |
| `aperture docs search "<task>"` | Task-oriented documentation lookup returning Markdown (Phase 2). |

`aperture help exit-codes` documents the exit-code taxonomy directly inside the binary (supporting `--json` as well as human text).

### 4. Structured errors and exit codes

- **Parse interception and flag conflict enforcement.** `apps/cli` will switch from `Cli::parse()` to `Cli::try_parse()`. When parsing fails and raw arguments before `--` include `--json`, `aperture` emits the structured JSON error envelope on stderr and exits `2`. On `aperture dev verify spec`, the Phase 1 spec adds `conflicts_with` between `--json` and `--packet` (replacing PR #25's current behaviour where `--packet` wins silently) so combining them exits `2`.
- **Structured stderr error envelope.** On usage, configuration, auth, conflict, runtime or upstream failure under `--json`, `aperture` emits one JSON error object on stderr and leaves stdout empty (or cleanly ends an NDJSON stream):

  ```json
  {
    "schema_version": 1,
    "error": {
      "code": "EDGE_PORT_IN_USE",
      "message": "Port 8080 is already in use.",
      "hint": "Free port 8080 or pass --edge-port / APERTURE_EDGE_PORT.",
      "next_actions": ["aperture dev up --edge-port 18080 --json"],
      "retryable": false,
      "exit_code": 1
    }
  }
  ```

  Required `error` fields: `code`, `message`, `hint`, `next_actions[]`, `retryable` and `exit_code`. Optional fields (omitted when absent): `retry_after_ms`, `docs_url`, `field_errors[]` (per-field validation details) and `may_have_taken_effect` (boolean on ambiguous mutation failures). Check commands that finish and report failing checks (`dev verify`, `dev role check`, `doctor`) still write their JSON report to stdout and exit `1`.
- **Compact 6-code exit taxonomy.** Identical in text and `--json` modes and documented via `aperture help exit-codes`:

  | Exit code | Meaning |
  |---|---|
  | `0` | Success |
  | `1` | Runtime or check failure |
  | `2` | CLI usage, argument, or configuration error (`clap` default) |
  | `3` | Resource not found, precondition failed, or conflict (including idempotency mismatch) |
  | `4` | Authentication required or expired (distinct from authenticated-without-workspace context) |
  | `5` | Transient or upstream service unavailable (retryable; non-idempotent failures warn mutation may have taken effect) |

### 5. Context budget, structured input, and trust boundaries (Phase 2)

- **Context-budget controls.** List and query commands support `--fields` (field projection), `--jq` (in-process filtering via `jaq-core`, no external `jq` binary), `--limit` and `--cursor`. When output is capped or paginated to stay within agent tool-output budgets, responses stay valid JSON and carry explicit truncation metadata (`truncated: true`, `next_cursor`, and a narrowing `hint`) — never mid-JSON slicing.
- **Raw JSON input.** Complex mutating commands accept structured payloads via `--input -` (stdin) or `--input @file`, validated against the exact `schemars` schema exposed by `aperture schema`.
- **Adversarial input hardening.** Before building URLs or filesystem paths, `apps/cli` rejects ASCII control characters (`< 0x20`), `?`, `#` and `%` inside resource IDs, and `..` path-traversal segments, failing with exit `2` and `field_errors`.
- **Untrusted-output boundary.** Scraped web pages, citations and AI probe responses are untrusted external content. CLI output isolates them strictly in data fields, strips terminal/ANSI control sequences in text mode, and never interpolates untrusted strings into `hint` or `next_actions`.

### 6. Safety, consent, dry-run, and idempotency

- **Unpipeable and resource-specific consent.** Destructive commands never read confirmation from piped stdin and never accept `--yes` from `cli.yaml` or environment variables. Non-interactive runs require explicit per-invocation `--yes` for destructive operations (such as `dev down`) and `--confirm <name-or-id>` (Phase 2) for irreversible data deletion, proving the caller named the exact target.
- **Credential-free `--dry-run`.** Mutating commands support `--dry-run` without requiring valid credentials, emitting the exact planned side effects — files to create or update (such as `deploy/config/.env` in `dev up`), container actions (`dev down`), or HTTP requests — in both text and `--json`.
- **Idempotency and ambiguous failures (Phase 2).** Mutating API commands accept `--idempotency-key`; reusing a key with different parameters maps HTTP `409` to exit `3`. On a timeout or interrupt where a non-idempotent mutation may already have executed, the error sets `retryable: false`, `may_have_taken_effect: true`, and places a read-only inspection command in `next_actions`.

### 7. Environment, TTY, agent detection, and configuration boundary

- **`AGENTS.md` §Configuration boundary.** Per-invocation flags (`--json`, `--dry-run`, `--yes`, `--confirm`, `--fields`, `--jq`, `--limit`, `--input`, `--idempotency-key`) intentionally stay outside `apps/cli`'s typed configuration schema (`cli.yaml` / `APERTURE_*`), so they govern one invocation only and never stick across shells or nested commands.
- **External environment variables.** Standard cross-tool variables (`NO_COLOR`, `FORCE_COLOR`, `CI`, `AI_AGENT` and vendor detection variables) live outside the `APERTURE_` namespace and are read outside `aperture-platform::config::Schema::load`, preserving strict rejection of unknown `APERTURE_*` keys.
- **Color and non-interactive gating.** Terminal output uses `anstream` and `std::io::IsTerminal`, honoring `NO_COLOR` (taking precedence over `FORCE_COLOR`). Non-interactive mode activates whenever stdin is not a terminal, `CI` is set, or `--json` is active: `aperture` never blocks waiting on a TTY prompt and instead fails fast with a structured error naming the required flag or environment variable.
- **Read-only agent detection.** `aperture` detects `AI_AGENT` (per `agentsmd/agents.md#136`) plus vendor environment variables strictly as an **unauthenticated read-only hint**: it prepends discovery guidance (`cli search`, `schema`, `--json`) to `--help` output and adds client attribution headers on API calls. Detection never implicitly switches stdout to JSON, never bypasses authorization, and never waives confirmations.

### 8. Headless authentication (Phase 2)

- **Three-state status.** `aperture auth status --json` models three explicit states rather than a boolean: `unauthenticated` (exits `4`), `authenticated_no_context` (valid credentials without an active workspace — precondition failure, exit `3`, distinct from exit `4`, with `next_actions` to select context), and `ready` (exit `0`).
- **Browserless login and token sources.** Non-TTY `aperture auth login --json` emits an authorization URL and poll handle instead of opening a local browser. Headless tokens use `APERTURE_TOKEN` or `APERTURE_TOKEN_FILE`, declared as a secret key in `apps/cli`'s typed config schema and never allowed in `cli.yaml` (`AGENTS.md` §Configuration).

### 9. Adopted crates and packaging boundary (ADR 0000, ADR 0008)

Verified on 9 Dec 2026 against ADR 0000's 12-month maintenance bar:

| Crate / stdlib | Version | Role |
|---|---|---|
| `clap` | `4.6` (adopted) | CLI parsing (`global = true`, `conflicts_with`, `try_parse`) and command introspection |
| `serde` / `serde_json` | `1` (adopted) | Typed serialization for JSON documents and NDJSON streams |
| `schemars` | `1.2` | JSON Schema generation for `aperture schema`, `--input` validation, MCP and `SKILL.md` |
| `thiserror` | `2.0` | Typed error enums mapped to structured error codes and exit codes |
| `anstream` | `1.0` | ANSI stream handling respecting `NO_COLOR`, `FORCE_COLOR` and TTY state |
| `jaq-core` | `3.1` | In-process `--jq` filtering without an external `jq` binary (Phase 2) |
| `rmcp` | `3.12` | Official Rust MCP SDK for the thin `aperture mcp` adapter (Phase 2) |
| `std::io::IsTerminal` | stdlib | TTY detection on stdin, stdout and stderr |

- **Not adopted:** `miette` (last release `2025-04-27`) fails ADR 0000's 12-month bar and is not adopted here; diagnostics use `thiserror` and `anstream`.
- **OpenAPI client codegen:** Any OpenAPI client generator chosen for M0c product commands (for example `progenitor`, licenced MPL-2.0) must satisfy ADR 0008 and `quality/dependencies.yaml` before adoption.
- **`development` Cargo feature boundary:** Repo-only `dev` commands and their dependency on `tools/delivery/` live behind a `development` Cargo feature compiled out of customer release builds; product commands inherit the exact same CLI contract from M0c onward.

## Phased delivery

- **Phase 1 (immediately after PR #25 / `001-delivery-tooling` merges):**
  - Global `--json`, NDJSON streaming, `schema_version`, and zero stdout pollution via explicit subprocess `Stdio`.
  - Compact 6-code exit taxonomy and `aperture help exit-codes`.
  - Structured stderr error envelope, `Cli::try_parse()` parse-error interception, and `--json` / `--packet` `conflicts_with` on `aperture dev verify spec`.
  - `NO_COLOR` / `anstream` / `std::io::IsTerminal`, TTY/`CI` non-interactive gating, and read-only `AI_AGENT` detection.
  - Credential-free `--dry-run` and unpipeable consent on destructive `dev` commands (`dev down`, plus `dev up` preview of `deploy/config/.env`).
  - `aperture doctor --json` for environment and stack diagnostics.
  - Baseline `aperture schema` and `aperture cli search` on existing commands, plus golden JSON contract tests in CI.
- **Phase 2 (M0c+ product commands):**
  - Full `aperture cli search` (local index + keyword sidecar, ≤5 results, hidden excluded), `aperture schema <cmd>` / `--list` with input skeletons, and `aperture docs search`.
  - `--fields`, `--jq` (`jaq-core`), `--limit` and `--cursor` with explicit truncation metadata (`truncated`, `next_cursor`, narrowing `hint`).
  - Raw JSON input (`--input -` / `--input @file`), `--confirm <name-or-id>`, and `--idempotency-key` (`409` / exit `3` mismatch).
  - Adversarial input hardening (`< 0x20`, `?`/`#`/`%` in IDs, `..` traversal) and untrusted-output boundary for scraped/AI probe content.
  - Three-state headless auth (`aperture auth status --json`, non-TTY browserless flow, `APERTURE_TOKEN` / `APERTURE_TOKEN_FILE`).
  - Thin `aperture mcp` adapter (`rmcp`) and shipped `SKILL.md` generated from the same `schemars` contract, alongside the `development` Cargo feature boundary for release builds.

## Alternatives considered

- **Per-subcommand `--json` only.** Rejected: easy to omit on new commands, inconsistent in flag placement and error shape, and forces agents to probe which subcommands support JSON.
- **`--format json|text` or `-o json`.** Rejected: duplicates the `--json` spelling already established in `AGENTS.md`, ADR 0004 and spec 001 with no other structured serialization format needed (`--packet` renders a Markdown review packet, not a generic format).
- **Single-dash `-json`.** Rejected: POSIX and `clap` parse `-json` as four short flags (`-j`, `-s`, `-o`, `-n`), conflicting with standard CLI conventions and every other long flag in `aperture`.
- **Plain stderr errors only.** Rejected: forces agents under `--json` to scrape prose to separate bad flags, missing auth, conflicts, taken ports and retryable outages.
- **`sysexits.h` exit codes (64–78).** Rejected: explicitly deprecated by FreeBSD's own `sysexits(3)` man page and poorly matched to API and cloud CLI failure modes.
- **Separate `--agent` global flag.** Rejected: introduces a second output/behaviour axis beside `--json`, invites conflating agent detection with consent or authorization bypasses, and duplicates TTY/`CI` non-interactive gating.
- **Embedded LLM `aperture ask` command.** Rejected: nondeterministic, requires model keys and network access inside the CLI, and is untestable in offline BDD — unlike Cloudflare `cf`'s deterministic `cli search` / `schema` / `docs search` triad.
- **Hand-written MCP server and `SKILL.md` separate from the CLI.** Rejected: duplicates domain logic and guarantees schema drift between CLI flags, MCP tools and agent instructions.

## Consequences

- Delivered through dedicated specs in the normal BDD pipeline (ADR 0003, ADR 0010) after M0b merges, rather than expanding bootstrap PR #25. Phase 1 is Tier 2 where it modifies `dev` delivery commands (ADR 0009).
- Per `AGENTS.md`, any new domain or CLI terms used in BDD scenarios must be added to `docs/glossary.md` in the implementing spec PR for human approval.
- Every subprocess launched by `apps/cli` must configure `Stdio` explicitly; contract tests enforce clean stdout under `--json`.
- Follow-up housekeeping tracked separately: remove the stale `miette` example from ADR 0000, and reconcile MPL-2.0 (`progenitor` or an alternative OpenAPI generator) with ADR 0008 and `quality/dependencies.yaml` before M0c.
