# 0011. AI-native CLI architecture and contract

Status: accepted

## Context

Aperture is operated by both people and coding or AI agents — during local development and verification (ADR 0003, ADR 0004, ADR 0009) and, from M0c onward, across customer-facing product commands. Today `apps/cli` (`aperture`) is human-oriented and incomplete for automation:

- On `main`, `apps/cli` exposes `dev up`, `dev down`, `dev status` and `dev logs`. It calls `Cli::parse()`, prints plain-text errors to stderr (`aperture: <message>`), lets child processes (`bazel`, `docker compose`) inherit stdout directly, writes `deploy/config/.env` silently during `dev up`, and has no `--dry-run` preview for `dev up` or `dev down`.
- Spec 001 (`001-delivery-tooling`) introduces `aperture dev doctor` and isolates `dev` delivery commands behind the `development` Cargo feature (`default = []`, `development = ["dep:aperture-delivery"]`), and adds local `--json` flags on four `dev` commands (`dev role check`, `dev verify spec`, `dev verify dependencies`, `dev verify branch`). It still calls `Cli::parse()` without intercepting parse failures into JSON, emits a bare JSON array from `dev verify dependencies --json`, and on `dev verify spec` currently lets `--packet` silently override `--json`.
- Neither `main` nor spec 001 defines schema discovery, envelope versioning, context-budget controls, consent and dry-run rules, headless authentication, or a single contract shared across CLI, MCP and agent documentation.

Before M0c adds product commands, `aperture` needs one architectural contract. Leading CLIs treat agents as first-class callers rather than bolting on wrappers: Cloudflare's `cf` CLI replaces ad-hoc help scraping with a deterministic three-command discovery triad (`cf cli search`, `cf schema`, `cf docs search`) backed by typed schemas. Establishing this contract now prevents retrofitting every future command and keeps CLI, MCP and skill docs from drifting apart.

## Decision

### 1. One contract, multiple faces

`apps/cli` owns one typed command and schema contract — its `clap` command tree, `serde` / `schemars` request and response types, and generated OpenAPI clients for product commands — and projects it onto three thin surfaces with no duplicated domain logic:

- **CLI (`aperture`):** concise human output by default; deterministic `--json` and NDJSON for scripts and agents.
- **MCP (`aperture mcp`, Phase 2):** a thin `rmcp` adapter exposing the same typed operations and `schemars` definitions, avoiding parallel business logic or an MCP abstraction tax.
- **Agent documentation (`SKILL.md` and `aperture schema`):** generated from the same `clap` + `schemars` contract so instructions stay synchronized with the binary.

### 2. Global `--json`, streaming NDJSON, and stdout hygiene

- **Single machine-output switch.** Define `--json` once on the root `Cli` parser with `#[arg(long, global = true)]`, accepted before or after any subcommand across both `dev` and product commands.
- **Versioned object envelopes.** Every `--json` request/response command emits a single top-level JSON **object** carrying integer `schema_version` (`1` initially). Existing spec 001 object payloads inherit global `--json`, keep their fields, and add `schema_version: 1`; `verification.json` written to disk by `dev verify` also carries `schema_version: 1` so stdout and the on-disk artifact match. Top-level array payloads from spec 001 — specifically `dev verify dependencies --json` — are wrapped in an object (for example `{ "schema_version": 1, "problems": [...] }`), explicitly superseding the affected spec 001 scenario(s) under ADR 0009.
- **Versioned NDJSON streams.** Streaming commands (such as `aperture dev logs <service> --follow --json` and future probe-run watchers) emit newline-delimited JSON (**NDJSON**): one self-contained JSON object per line with `"schema_version": 1`, flushed as each event arrives.
- **Zero stdout pollution and parseable stderr.** Under `--json`, progress lines, banners, deprecation notices and child-process output (`bazel`, `docker compose`, `git`, test runners) are never emitted as unstructured prose to stdout or stderr. Every subprocess spawned by `apps/cli` configures `Stdio` explicitly: under `--json`, child stdout and stderr are captured into structured fields (or suppressed), keeping stdout machine-clean and stderr strictly reserved for one compact single-line JSON error object (raw child output streaming remains human/text-mode behaviour).
- **Keep metadata inside stdout JSON.** Pagination cursors and truncation metadata live inside the stdout JSON object, never on stderr; paired with the compact single-line stderr error envelope (§4), `2>&1` captures never corrupt JSON or NDJSON (remaining strictly one JSON object per line even on streaming failure) and stdout-only captures never drop cursors.
- **Diagnostics.** Phase 1 adds `--json` to spec 001's `aperture dev doctor` under the same envelope (exit `0` healthy, `1` failing checks). Phase 2 adds a product-level `aperture doctor --json` for customer runtime, API and auth checks that delegates to `dev doctor` checks when compiled with `development`.
- **Golden JSON contract tests.** Every command's success payload and error envelope is guarded by golden JSON contract tests in CI.

### 3. Deterministic discovery triad

Modelled on Cloudflare `cf`'s three-command discovery triad, `aperture` provides deterministic, offline-capable discovery with no embedded LLM:

| Command | Phase 1 | Phase 2 |
|---|---|---|
| `aperture cli search "<task>"` | Indexes `clap` command metadata only; returns at most 5 `{command, summary}` matches and excludes hidden commands. | Adds a curated keyword sidecar for task-oriented synonyms. |
| `aperture schema <cmd>` / `--list` | Emits JSON Schema for arguments, flags and output envelopes. | Adds fillable input skeletons (`--skeleton`) for structured payloads. |
| `aperture docs search "<task>"` | — | Task-oriented documentation lookup returning Markdown. |

`aperture help exit-codes` documents the exit-code taxonomy inside the binary (in both human text and `--json`).

### 4. Structured errors and exit codes

- **Parse interception and flag conflicts.** `apps/cli` switches from `Cli::parse()` to `Cli::try_parse()`. `clap`'s `DisplayHelp` and `DisplayVersion` error kinds continue printing text to stdout and exiting `0` — `--json` never converts `--help` or `--version` into JSON (callers use `aperture schema` for machine-readable discovery). For all other parse errors where raw arguments before `--` include `--json`, `aperture` emits the structured JSON error envelope on stderr and exits `2`. On `aperture dev verify spec`, Phase 1 adds `conflicts_with` between `--json` and `--packet` (replacing spec 001's silent `--packet` override) so combining them exits `2`.
- **Structured stderr error envelope.** On usage, configuration, auth, conflict, runtime or upstream failure under `--json`, `aperture` writes one **compact single-line JSON** error object (no embedded newlines, terminated by a single `\n`) to stderr and leaves stdout empty (or cleanly ends an NDJSON stream), so even `2>&1` captures on an NDJSON stream remain strictly one JSON object per line (pretty-printed below for readability):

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

  Required `error` fields: `code`, `message`, `hint`, `next_actions[]`, `retryable` and `exit_code`. Optional fields (omitted when absent): `retry_after_ms`, `docs_url`, `field_errors[]` (per-field validation details) and `may_have_taken_effect` (boolean on ambiguous mutation failures). Diagnostic and status commands that complete and report a structured result still write their versioned JSON payload to stdout with empty stderr: check commands (`dev verify`, `dev role check`, `dev doctor`, and Phase 2 `doctor`) exit `1` on failing checks, and `aperture auth status --json` (§8) exits `0` (`ready`), `3` (`authenticated_no_context`), or `4` (`unauthenticated`). When those commands fail to execute or cannot determine status (for example unreadable config/secret files or an unreachable auth backend), they write the compact single-line stderr JSON error envelope above with empty stdout.
- **Compact 6-code exit taxonomy.** Identical in text and `--json` modes and documented via `aperture help exit-codes`:

  | Exit code | Meaning |
  |---|---|
  | `0` | Success |
  | `1` | Runtime or check failure |
  | `2` | CLI usage, argument, confirmation, or configuration error (`clap` default) |
  | `3` | Resource not found, precondition failed, or conflict (including idempotency mismatch) |
  | `4` | Authentication required or expired (distinct from authenticated-without-workspace context) |
  | `5` | Transient or upstream service unavailable (failure class; `error.retryable` is authoritative) |

  Exit code `5` identifies the transient/upstream failure *class*, while `error.retryable` is the authoritative retry decision: read or idempotent operations exit `5` with `retryable: true`, whereas an ambiguous timeout on a non-idempotent mutation exits `5` with `retryable: false` and `may_have_taken_effect: true`.

### 5. Context budget, structured input, and trust boundaries (Phase 2)

- **Context-budget controls.** List and query commands support `--fields` (field projection), `--jq` (in-process via `jaq-core`, no external `jq` binary), `--limit` and `--cursor`. Capped or paginated responses stay valid JSON and carry explicit truncation metadata (`truncated: true`, `next_cursor` and a narrowing `hint`) — never mid-JSON slicing.
- **Raw JSON input.** Complex mutating commands accept structured payloads via `--input -` (stdin) or `--input @file`, validated against the same `schemars` schema exposed by `aperture schema`.
- **Adversarial input hardening.** Before building URLs or filesystem paths, `apps/cli` rejects ASCII control characters (`< 0x20`), `?`, `#` and `%` inside resource IDs, and `..` path-traversal segments, failing with exit `2` and `field_errors`.
- **Untrusted-output boundary.** Scraped web pages, citations and AI probe responses are untrusted external content. CLI output isolates them in data fields, strips terminal/ANSI escape sequences in text mode, and never interpolates untrusted strings into `hint` or `next_actions`.

### 6. Safety, consent, dry-run, and idempotency

- **Credential-free `--dry-run`.** Mutating commands — including `dev up` (previewing `deploy/config/.env` generation and Compose startup), `dev down` (previewing container teardown) and Phase 2 API mutations — support `--dry-run` without requiring valid credentials, emitting exact planned side effects in both text and `--json`.
- **Unpipeable and resource-specific consent.** Plain `dev down` stops and removes containers without destroying data and continues working non-interactively without prompting (preserving delivered spec 000 tests). Unpipeable consent applies only to data-destroying or irreversible operations: `dev down --volumes` (when added) requires `--yes`, and Phase 2 irreversible data deletions require `--confirm <name-or-id>`. Destructive commands never read confirmation from piped stdin and never accept `--yes` from `cli.yaml` or environment variables. When invoked without a TTY (or under `--json` / `CI`) without the required `--yes` or `--confirm`, they fail fast with exit `2`, `error.code: "CONFIRMATION_REQUIRED"`, and `next_actions` naming the exact retry command.
- **Idempotency and ambiguous failures (Phase 2).** Mutating API commands accept `--idempotency-key`; reusing a key with different parameters maps HTTP `409` to exit `3`. On a timeout or interrupt after a non-idempotent mutation may have been dispatched, the command exits `5` with `retryable: false`, `may_have_taken_effect: true`, and a read-only inspection command in `next_actions`.

### 7. Environment, TTY, agent detection, and configuration boundary

- **`AGENTS.md` §Configuration boundary.** Per-invocation flags (`--json`, `--dry-run`, `--yes`, `--confirm`, `--fields`, `--jq`, `--limit`, `--input`, `--skeleton`, `--idempotency-key`) live outside `apps/cli`'s typed config schema (`cli.yaml` / `APERTURE_*`) so they apply to one invocation only and never stick across shells or child commands.
- **External environment variables.** Cross-tool variables (`NO_COLOR`, `FORCE_COLOR`, `CI`), the proposed `AI_AGENT` variable (`agentsmd/agents.md#136`) and vendor detection variables live outside the `APERTURE_` prefix and are read outside `aperture-platform::config::Schema::load`, preserving strict rejection of unknown `APERTURE_*` keys.
- **Color and non-interactive gating.** Terminal output uses `anstream` and `std::io::IsTerminal`, honoring `NO_COLOR` over `FORCE_COLOR`. Non-interactive mode activates whenever stdin is not a terminal, `CI` is set, or `--json` is active: `aperture` never blocks on a TTY prompt and instead fails fast with a structured error naming the required flag or environment variable.
- **Read-only agent detection.** `aperture` detects the proposed `AI_AGENT` environment variable (`agentsmd/agents.md#136`) plus vendor environment variables strictly as an **unauthenticated read-only hint**: it prepends discovery guidance (`cli search`, `schema`, `--json`) to `--help` output and adds client attribution headers on API calls. Detection never implicitly switches stdout to JSON, never bypasses authorization, and never waives confirmations.

### 8. Headless authentication (Phase 2)

- **Three-state status.** When `aperture auth status --json` successfully determines state, it writes its versioned status JSON object to stdout with empty stderr (see §4) and reports one of three explicit states rather than a boolean: `ready` (exit `0`), `authenticated_no_context` (valid credentials without an active workspace — precondition failure, exit `3`, distinct from exit `4`, with `next_actions` to select context), or `unauthenticated` (exit `4`). If `aperture auth status --json` fails to determine auth status (for example unreadable config/secret files or an unreachable auth backend), it writes the compact single-line stderr JSON error envelope (§4) with empty stdout.
- **Browserless login and token sources.** Non-TTY `aperture auth login --json` emits an authorization URL and poll handle instead of launching a browser. Headless tokens use `APERTURE_TOKEN` or `APERTURE_TOKEN_FILE`, declared as a secret key in `apps/cli`'s typed config schema and never allowed in `cli.yaml` (`AGENTS.md` §Configuration).

### 9. Adopted crates and packaging boundary (ADR 0000, ADR 0008)

Candidate crate versions and release currency were checked on 9 Dec 2026 against ADR 0000:

| Crate / stdlib | Version | Role | Adoption-bar note |
|---|---|---|---|
| `clap` | `4.6` | CLI parsing (`global`, `conflicts_with`, `try_parse`) and introspection | Already adopted |
| `serde` / `serde_json` | `1` | Typed JSON and NDJSON serialization | Already adopted |
| `anstream` | `1.0` | ANSI stream handling (`NO_COLOR`, `FORCE_COLOR`, TTY) | Current (9 Dec 2026); full ADR 0000 check at adoption |
| `rmcp` | `3.12` | Official Rust MCP SDK for thin `aperture mcp` adapter (Phase 2) | Current (9 Dec 2026); full ADR 0000 check at adoption |
| `schemars` | `1.2` | JSON Schema for `aperture schema`, `--input`, MCP and `SKILL.md` | Current (9 Dec 2026); single-maintainer non-security crate (accepted and recorded under ADR 0000) |
| `thiserror` | `2.0` | Typed error enums mapped to error codes and exit codes | Current (9 Dec 2026); single-maintainer non-security crate (accepted and recorded under ADR 0000) |
| `jaq-core` | `3.1` | In-process `--jq` filtering (Phase 2) | Current (9 Dec 2026); single-maintainer non-security crate (accepted and recorded under ADR 0000) |
| `std::io::IsTerminal` | stdlib | TTY detection on stdin, stdout and stderr | Rust stdlib |

- **Adoption-bar enforcement (ADR 0000):** Under ADR 0000's advisory and risk-tiered bar, single-maintainer non-security crates (`schemars`, `thiserror`, `jaq-core`) are accepted and recorded at adoption rather than requiring ADR exceptions, while security-sensitive surfaces (auth, crypto, transport, deserialization, sandboxing) still require more than one maintainer or a backing organisation. The full ADR 0000 bar — including zero open applicable RustSec/OSV CVEs or unmaintained advisories — is verified when each crate is adopted in its implementing spec; planned nightly monitoring (not yet running on `main`) will watch adopted dependencies specifically for newly published CVEs, unmaintained advisories and maintenance health.
- **Not adopted:** `miette` `7.6.0` (last released `2025-04-27`) is not adopted; `anstream` and `thiserror` cover output and typed errors.
- **OpenAPI client codegen (ADR 0008):** Under ADR 0008's 3-tier licence policy, unmodified file-level `MPL-2.0` (`progenitor` / `progenitor-client` used without inlining MPL client source) sits in Tier A, eliminating the earlier licence reconciliation blocker while keeping `quality/dependencies.yaml` aligned before M0c adoption.
- **`development` Cargo feature boundary:** Already established by spec 001 (`default = []`, `development = ["dep:aperture-delivery"]`), compiling repo-only `dev` commands out of customer release builds while product commands inherit the exact same CLI contract from M0c onward.

## Phased delivery

- **Phase 1 (immediately after spec 001 / `001-delivery-tooling` merges):**
  - Global `--json`, top-level object `schema_version` (including wrapping `dev verify dependencies --json` and versioning `verification.json` on disk), NDJSON streaming, and zero stdout pollution via explicit subprocess `Stdio`.
  - Compact 6-code exit taxonomy and `aperture help exit-codes`.
  - Structured stderr error envelope, `Cli::try_parse()` interception (preserving `DisplayHelp`/`DisplayVersion` as exit `0` text), and `--json` / `--packet` `conflicts_with` on `aperture dev verify spec`.
  - `NO_COLOR` / `anstream` / `std::io::IsTerminal`, TTY/`CI` non-interactive gating, and read-only detection of the proposed `AI_AGENT` variable.
  - Credential-free `--dry-run` on `dev up` (previewing `deploy/config/.env` and Compose actions) and `dev down` (previewing container teardown), keeping plain `dev down` non-interactive.
  - Unpipeable `--yes` consent (exit `2`, `CONFIRMATION_REQUIRED`) reserved for data-destroying operations (`dev down --volumes` when added).
  - `aperture dev doctor --json` for environment and stack diagnostics.
  - Baseline `aperture cli search` (`clap` metadata only, ≤5 results, hidden excluded) and `aperture schema` (flags, arguments and output schemas), plus golden JSON contract tests in CI.
- **Phase 2 (M0c+ product commands):**
  - Hand-tuned keyword sidecar for `aperture cli search`, fillable input skeletons (`--skeleton`) for `aperture schema`, and `aperture docs search`.
  - Product-level `aperture doctor --json` (delegating to `dev doctor` checks when built with `development`).
  - `--fields`, `--jq` (`jaq-core`), `--limit` and `--cursor` with explicit truncation metadata (`truncated`, `next_cursor`, narrowing `hint`).
  - Raw JSON input (`--input -` / `--input @file`), `--confirm <name-or-id>` for irreversible deletes, and `--idempotency-key` (`409` / exit `3` mismatch).
  - Adversarial input hardening (`< 0x20`, `?`/`#`/`%` in IDs, `..` traversal) and untrusted-output boundary for scraped/AI probe content.
  - Three-state headless auth (`aperture auth status --json`, non-TTY browserless flow, `APERTURE_TOKEN` / `APERTURE_TOKEN_FILE`).
  - Thin `aperture mcp` adapter (`rmcp`) and shipped `SKILL.md` generated from the same `schemars` contract.

## Alternatives considered

- **Per-subcommand `--json` only.** Rejected: easy to omit on new commands, inconsistent in flag placement and error shape, and forces agents to probe which subcommands support JSON.
- **`--format json|text` or `-o json`.** Rejected: duplicates the `--json` spelling already established in `AGENTS.md`, ADR 0004 and spec 001 with no other structured format needed (`--packet` renders a Markdown review packet, not a generic serializer).
- **Single-dash `-json`.** Rejected: POSIX and `clap` parse `-json` as four short flags (`-j`, `-s`, `-o`, `-n`), conflicting with every other long flag in `aperture`.
- **Plain stderr errors only.** Rejected: forces agents under `--json` to scrape prose to distinguish usage errors, missing auth, conflicts, taken ports and transient outages.
- **`sysexits.h` exit codes (64–78).** Rejected: explicitly deprecated by FreeBSD's own `sysexits(3)` man page and poorly matched to API and cloud CLI failure modes.
- **Separate `--agent` global flag.** Rejected: adds a second behavioural axis beside `--json`, invites conflating agent detection with consent or authorization bypasses, and duplicates TTY/`CI` non-interactive gating.
- **Embedded LLM `aperture ask` command.** Rejected: nondeterministic, requires model keys and network access inside the CLI, and is untestable in offline BDD — unlike Cloudflare `cf`'s deterministic `cli search` / `schema` / `docs search` triad.
- **Hand-written MCP server and `SKILL.md` separate from the CLI.** Rejected: duplicates domain logic and guarantees schema drift between CLI flags, MCP tools and agent instructions.

## Consequences

- Delivered through dedicated specs in the normal BDD pipeline (ADR 0003, ADR 0010) after M0b merges, rather than expanding bootstrap spec 001. Phase 1 is Tier 2 where it modifies `dev` delivery commands (ADR 0009), and supersedes affected spec 001 scenarios where array outputs move into versioned objects.
- Per `AGENTS.md`, any new domain or CLI terms introduced in BDD scenarios must be added to `docs/glossary.md` in the implementing spec PR for human approval.
- Every subprocess launched by `apps/cli` configures `Stdio` explicitly; contract tests verify clean stdout under `--json`.
- Crate adoption and OpenAPI client codegen follow ADR 0000's advisory and risk-tiered bar and ADR 0008's 3-tier licence policy (with `quality/dependencies.yaml` kept aligned): the full ADR 0000 bar (including zero open applicable RustSec/OSV CVEs or unmaintained advisories) is verified at adoption, and planned nightly monitoring (not yet running on `main`) will track newly published CVEs, unmaintained advisories and maintenance health.
