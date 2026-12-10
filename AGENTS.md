# AGENTS.md — Context for AI Assistants

**Aperture** is open-source AI visibility infrastructure: how visible a brand is inside AI systems, why, and what to do about it. Self-hosted, bring your own model keys.

## Core Principle: Adopt, Don't Build

Don't reinvent the wheel. Any concern that is not Aperture's product differentiator uses a maintained library, service or open specification; our code is the domain logic plus thin glue.

- **Build:** visibility analysis (mentions, citations, scoring), the action layer and domain model, ingestion and classification rules, agent and content workflows, CLI command tree, MCP tool mapping, product screens.
- **Adopt:** everything else — UI components (e.g. shadcn/ui, assistant-ui, Ory Elements), CLI parsing and terminal output (e.g. clap and its ecosystem in Rust), auth, crypto, transport, storage, retries, schedulers, outboxes, codegen, migrations, release tooling.
- **Adoption bar:** advisory-first and risk-tiered (ADR 0000) — a licence that fits ADR 0008; zero open applicable RustSec/OSV CVEs or unmaintained advisories on the code path we use; activity signal (commits or maintainer issue activity in the last 12 months, a release in the last 24 months, or — for a finished utility — no unmaintained advisory and a responsive tracker); single-maintainer libraries are accepted and recorded as such, while more than one maintainer or a backing organisation is required for security-sensitive surfaces (auth, crypto, transport, deserialization, sandboxing); works in our language and under Bazel; usable by coding agents.
- **Exceptions:** hand-writing something on the "adopt" side needs an ADR in `docs/adr/` naming the candidates considered and why each failed the bar.

## Core Principle: Behavior by Example (BDD)

We specify what the product does with concrete examples, in the words of the domain, before anyone writes a test or code. This is behaviour-driven development as a practice (Dan North) and specification by example (Gojko Adzic). It is not a test framework.

- **Language:** `docs/glossary.md` is the only source of domain words. Specs, tests, API names, events and UI copy use those words. Humans own the glossary. A spec that needs a new word adds it in the same change, and the human approves the word together with the scenarios.
- **Scenarios are the acceptance criteria.** Each one is a Gherkin scenario in `specs/NNN-slug/spec.md`: one persona, exactly one When, and a Then that names something a person can observe (screen text, an HTTP status, an event on a topic, a journal entry). It carries a unique `@AC-n` tag and a `@persona-*` tag. A rule nobody could point at is sent back.
- **Examples, not matrices.** A handful of related inputs is a Scenario Outline with an Examples table. A combinatorial rule (every endpoint by every persona) stays a generated table, and one scenario points at it. A mathematical rule (scoring, parsing) stays a property test named in the spec. Forcing those into Gherkin hides the data.
- **The scenario is executed by an ordinary test.** The test author writes a Playwright, API or CLI test whose title cites `@AC-n` and whose assertions are the Then lines. There is no step-definition layer and no Cucumber, Behave, pytest-bdd, Gauge or SpecFlow runner. A step definition is a place a scenario can pass while asserting nothing.
- **Traceability:** every scenario has exactly one acceptance test, and every acceptance test cites exactly one scenario. `aperture dev spec check` parses the scenarios with a Gherkin parser and the `scenario-trace` check enforces the mapping. A scenario nothing runs is a comment. A test with no scenario is behaviour nobody asked for.
- **The conversation is the spec gate.** The human reads each scenario as an example and rejects any Then they could not observe. That approval is the whole of the BDD conversation in a one-person project.

## Core Principle: Nobody Grades Their Own Work

Features are delivered by separate agent sessions that hand off through files in the repo, never through transcripts. A session works in exactly one role.

| Role | Reads | Writes | Must not |
|------|-------|--------|----------|
| Spec author | Request, codebase, ADRs, `docs/glossary.md`, external research | `specs/NNN-slug/spec.md` (Gherkin scenarios tagged `@AC-n`, non-goals, superseded scenarios, open questions, risk tier; new glossary words), `plan.md`, and the contract changes in `openapi/` and `proto/` | Write code or tests |
| Test author | `spec.md`, public contracts (OpenAPI, proto, CLI surface) | One black-box acceptance test per scenario in `tests/acceptance/NNN-slug/`, titled with its `@AC-n`, and `specs/NNN-slug/acceptance.lock` | Read the implementation; add a step-definition layer |
| Implementer | `spec.md`, `plan.md`, acceptance tests (read-only) | Product code and its own unit/integration tests | Edit `tests/acceptance/**`, the lock, the contracts or a protected path |
| Verifier | `spec.md` and the PR diff; not the implementer's transcript | `specs/NNN-slug/verification.md` with a verdict and evidence per `AC-n`, plus its own held-out tests | Edit product code |

- **A role is a pull request.** A feature is three pull requests, merged in order: the spec, the tests, the delivery (implementer, then verifier). Each role works in its own session, in a directory that holds only what it may read, and ends every commit with `Spec`, `Role`, `Session`, `Agent` and `Model` trailers. Any coding agent and any model can take any role. `quality/roles.yaml` holds the paths per role; `docs/agents/` says how to start a session.
- **Gates:** a human approves the scenarios by merging the spec pull request. `scenario-trace` requires exactly one acceptance test per scenario and the other way around. An acceptance test is proven RED when it fails on an assertion, at the first step that needs something its spec adds, with every earlier step passing; then it is locked. Afterwards it stays byte-identical to the lock. It changes only when a later spec supersedes its scenario with a replacement test, or through a repair the maintainer accepted in `disputes.md`. Every spec, including the first two, ends with a `verification.md` from a separate verifier session. The verifier works from a clean clone and a clean stack. It runs CI, mutation testing on changed files, the flake run and the anti-cheat scan (skip markers, test-specific branches in product code, weakened assertions) before giving its own judgment. A human merges after reading the review packet.
- **The grader is protected.** CI builds the verification tooling from the merge base, never from the pull request. Protected paths (this file, `quality/`, `.github/`, `docs/agents/`, `docs/adr/`, `docs/glossary.md`, `tools/delivery/`, `tests/acceptance/`, the locks) need the maintainer's approval.
- **Human review, outcome first:** the verifier writes the PR description as a review packet in this order:
  1. Outcome: what a person can do now, and for which personas.
  2. Evidence per scenario: the Then line, then video, screenshots, command output or journal entries, with before and after for UI changes.
  3. Try it: commands to reach the feature as a persona.
  4. Unrequested changes: diff hunks that map to no AC.
  5. Changed expectations: snapshots, contracts, migrations, thresholds.
  6. Not verified: say "none" explicitly if everything ran.
  7. Where to read code: files flagged by the risk rules, with the reason.
  8. Scorecard and provenance: commit, environment, run IDs.

  The human judges whether this is what was wanted and reads code where the packet points. Tier 2 changes, new dependencies and new boundaries always get a code read, and a random sample of Tier 1 PRs gets one too. Tier 0 changes (documentation, configuration values, wording, dependency updates) need no spec: one pull request, checks pass, the maintainer reads the outcome.
- **Disputes:** if an acceptance test contradicts the spec, the implementer records it in `specs/NNN-slug/disputes.md` and stops. It never changes the test or special-cases the code to pass.
- **Third parties:** PRs and agent sessions only use local fakes that expose what they received (Mailpit for email; WireMock for Slack, Teams, webhooks and LLM APIs), so every side effect can be asserted. Provider sandboxes run in a nightly contract job that detects fakes drifting from the real APIs.

## Core Principle: Evidence, Not Gut Feeling

Verification is a scorecard, not an opinion. Every check at every layer (lint and types, security, architecture, unit, property and fuzz, database and migrations, events, workflows, service integration and authorization, contracts, acceptance, observability, performance, AI evals, deploy configuration, test quality) writes a standard machine-readable report: JUnit XML, SARIF, mutation-testing JSON, k6 or eval summaries.

- `aperture dev verify --json` merges the reports into `verification.json`. Each entry has a status, a metric, a threshold, evidence, the exact rerun command and a route (SPEC, TEST or IMPL) naming who acts on a failure.
- Thresholds live in `quality/thresholds.yaml` per risk tier. Agents read it; only humans change it, through an ADR.
- Mutation score on changed lines of domain and application code is the test-quality gate, from ten mutants; below that the survivors are listed for the verifier. Coverage is reported but never gated, because tests that assert nothing can inflate it.
- Design principles are enforced as checks, not left to review: tenant columns and schema grants (pgTAP), module boundaries (Spring Modulith, ArchUnit, import-linter, go-arch-lint, dependency-cruiser, Bazel `visibility`), no auth-mode switch in services (Semgrep), contract compatibility (oasdiff, buf breaking), workflow determinism (Temporal replay tests).
- Dependency rules are tests too:
  - **Direction:** domain code never depends on adapters (web, persistence, Kafka, Temporal, vendor SDKs), and no service depends on another service. Services depend only on `libs/*/platform`, `proto/` and generated clients.
  - **No cycles** at any level.
  - **Third-party policy:** Shipped dependencies must satisfy ADR 0008 (including a recorded Tier B entry where required), and no dependency may match a banned-package entry in `quality/dependencies.yaml`. There is one version of each direct dependency per language. A new direct dependency must pass the adoption bar, and the verifier records the evidence.
- Flaky tests are quarantined with an issue, never retried silently. A check whose result only a human can interpret does not count as verification.

## No Narrative Comments

Code carries no comment that explains, warns or justifies. Comments go stale, and a written justification becomes the pattern the next agent copies (Lauren Tan, *All Code Is Slop (Except Mine)*). Guidance goes where the next agent hits it when it breaks the rule: a lint diagnostic, a type, or a test.

- Allowed: license headers; comments a tool consumes (command help text, API and schema descriptions, build directives); generated and vendored code; and suppression comments (`nolint`, `noqa`, `eslint-disable`, `@SuppressWarnings`, `#[allow]`) that cite the rule id and a reason. A new suppression is counted by the verifier's anti-cheat scan.

## Code Is Memory

Agents copy whatever is in the repository, including the expedient workaround. So rules are written to leave nothing bad to copy.

- **Tests and code win over documents.** For delivered behavior, the acceptance tests, the contracts and the code are the truth. A plan, the architecture page and a delivered spec's prose record intent at the time they were written.

- **A new lint rule lands with zero violations.** The same pull request fixes or deletes every existing case. No baseline or allowlist file keeps the old pattern visible.
- **Lint messages teach.** A custom rule's message names the root cause, the fix and the ADR, and a test asserts that message. The diagnostic does the teaching a comment would have tried to do.
- **A strict ban beats a judgment call.** Where a rule needs nuance, ban the thing and allow one visible escape hatch. The bans live in lint config, not in this file.

## Configuration

One order in every language, highest first: flag, then environment variable, then YAML file, then the default compiled into the binary. Each deployable owns one typed schema; `libs/<lang>/platform` only loads it. A key has one name in every source (`database.url`, `APERTURE_DATABASE_URL`, `--database-url`); nesting in an environment variable is one underscore. A variable's name is derived from the schema and never parsed: the loader looks up exactly the names its schema declares, in every language. Two names in one schema that collide are refused at load, the `*_FILE` names included. A key path therefore has no segment chosen at run time; settings keyed by a free name come from the YAML file. An unknown key in a file or under `APERTURE_` fails. Secrets come from the environment or a mounted file named by a `*_FILE` variable, never from YAML, and the schema marks them secret. The browser receives only fields the schema marks public.

## Where Code Goes

- `services/` is the system. A service never imports another service. `core-api` is the only writer of Postgres, with one schema per module (ADR 0007); the other services hold no durable rows, except `notifier`'s private delivery ledger.
- `apps/` is a product a person runs (web app, `aperture` CLI, workbench, later the macOS app). Apps depend on generated clients and `libs/`, never on a service.
- `libs/<lang>/platform` configures adopted libraries (auth, telemetry, config, Kafka). It holds no domain code.
- `proto/` (events) and `openapi/` (the public API) are contracts. Nothing in them depends on anything else.
- `tools/delivery/` holds the delivery checks (ADR 0009). Nothing else lives in `tools/` until there is another real internal helper.

Domain-driven design here is the short set: bounded contexts, `docs/glossary.md`, ports and adapters, and a domain model only in the core domain (Workspace, Brand, ProbeRun, ContentDraft). Everything else is a transaction script.

## Editing AGENTS.md

- This file holds principles that are true everywhere. A nested `AGENTS.md` exists only in a deployable (`apps/*`, `services/*`), at most about 40 lines: what it owns, the command that checks it, and rules no linter can express yet.
- No directory maps, no file lists, no generated text. The agent can list a directory; a listing goes stale the day a file moves.
- A line is added only when a check cannot say it, in the same pull request as the code it describes. Mark it "until <check>" and delete it when the check lands.
- A correction from review becomes a lint, a type or a test first. Prose is the fallback.
- Cursor reads this file directly, so there is no separate Cursor rule. Do not copy these rules anywhere else.
- Role prompts for the four delivery roles live in `docs/agents/`. Decisions and their reasons live in `docs/adr/`.

## Commits

Conventional commits: `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`.
