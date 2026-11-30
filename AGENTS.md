# AGENTS.md — Context for AI Assistants

**Aperture** is open-source AI visibility infrastructure: it tracks how brands appear (or don’t) across ChatGPT, Perplexity, and other LLM-powered search engines. Self-hosted, bring your own API keys.

## Core Principle: Adopt, Don't Build

Don't reinvent the wheel. Any concern that is not Aperture's product differentiator uses a maintained library, service or open specification; our code is the domain logic plus thin glue.

- **Build:** visibility analysis (mentions, citations, scoring), the action layer and domain model, ingestion and classification rules, agent and content workflows, CLI command tree, MCP tool mapping, product screens.
- **Adopt:** everything else — UI components (e.g. shadcn/ui, assistant-ui, Ory Elements), CLI parsing and terminal output (e.g. clap and its ecosystem in Rust), auth, crypto, transport, storage, retries, schedulers, outboxes, codegen, migrations, release tooling.
- **Adoption bar:** a release in the last six months, more than one maintainer or a backing organisation, a licence compatible with shipping Aperture self-hosted, works in our language and build.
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
| Spec author | Request, codebase, ADRs, `docs/glossary.md`, external research | `specs/NNN-slug/spec.md` (Gherkin scenarios tagged `@AC-n`, non-goals, open questions, risk tier; new glossary words) and `plan.md` | Write code or tests |
| Test author | `spec.md`, public contracts (OpenAPI, proto, CLI surface) | One black-box acceptance test per scenario in `tests/acceptance/NNN-slug/`, titled with its `@AC-n`, and `specs/NNN-slug/acceptance.lock` | Read the implementation; add a step-definition layer |
| Implementer | `spec.md`, `plan.md`, acceptance tests (read-only) | Product code and its own unit/integration tests | Edit `tests/acceptance/**` or the lock |
| Verifier | `spec.md` and the PR diff; not the implementer's transcript | `specs/NNN-slug/verification.md` with a verdict and evidence per `AC-n`, plus its own held-out tests | Edit product code |

- **Gates:** a human approves the scenarios in `spec.md` before tests are written. `scenario-trace` requires exactly one acceptance test per scenario and the other way around. Acceptance tests must fail on `main` with an assertion failure (RED) before implementation starts, and must stay byte-identical to the lock afterwards. The verifier works from a clean checkout and a clean stack. It runs CI, mutation testing on changed files and the anti-cheat scan (skip markers, test-specific branches in product code, weakened assertions) before giving its own judgment. A human merges after reading `verification.md`.
- **Human review, outcome first:** the verifier writes the PR description as a review packet in this order:
  1. Outcome: what a user can do now, and for which personas.
  2. Evidence per scenario: the Then line, then video, screenshots, command output or journal entries, with before and after for UI changes.
  3. Try it: commands to reach the feature as a persona.
  4. Unrequested changes: diff hunks that map to no AC.
  5. Changed expectations: snapshots, contracts, migrations, thresholds.
  6. Not verified: say "none" explicitly if everything ran.
  7. Where to read code: files flagged by the risk rules, with the reason.
  8. Scorecard and provenance: commit, environment, run IDs.

  The human judges whether this is what was wanted and reads code where the packet points. Tier 2 changes, new dependencies and new boundaries always get a code read, and a random sample of Tier 1 PRs gets one too.
- **Disputes:** if an acceptance test contradicts the spec, the implementer records it in `specs/NNN-slug/disputes.md` and stops. It never changes the test or special-cases the code to pass.
- **Third parties:** PRs and agent sessions only use local fakes that expose what they received (Mailpit for email; WireMock for Slack, Teams, webhooks and LLM APIs), so every side effect can be asserted. Provider sandboxes run in a nightly contract job that detects fakes drifting from the real APIs.

## Core Principle: Evidence, Not Gut Feeling

Verification is a scorecard, not an opinion. Every check at every layer (lint and types, security, architecture, unit, property and fuzz, database and migrations, events, workflows, service integration and authorization, contracts, acceptance, observability, performance, AI evals, deploy configuration, test quality) writes a standard machine-readable report: JUnit XML, SARIF, mutation-testing JSON, k6 or eval summaries.

- `aperture dev verify --json` merges the reports into `verification.json`. Each entry has a status, a metric, a threshold, evidence, the exact rerun command and a route (SPEC, TEST or IMPL) naming who acts on a failure.
- Thresholds live in `quality/thresholds.yaml` per risk tier. Agents read it; only humans change it, through an ADR.
- Mutation score on changed lines is the test-quality gate. Coverage is reported but never gated, because tests that assert nothing can inflate it.
- Design principles are enforced as checks, not left to review: tenant columns and schema grants (pgTAP), module boundaries (Spring Modulith, ArchUnit, import-linter, go-arch-lint, dependency-cruiser, Bazel `visibility`), no auth-mode switch in services (Semgrep), contract compatibility (oasdiff, buf breaking), workflow determinism (Temporal replay tests).
- Dependency rules are tests too:
  - **Direction:** domain code never depends on adapters (web, persistence, Kafka, Temporal, vendor SDKs), and no service depends on another service. Services depend only on `libs/*/platform`, `proto/` and generated clients.
  - **No cycles** at any level.
  - **Third-party policy:** every library must be on the licence allow-list and not in `quality/dependencies.yaml` (bans with replacements). There is one version per library per language. A new direct dependency must pass the adoption bar, and the verifier records the evidence.
- Flaky tests are quarantined with an issue, never retried silently. A check whose result only a human can interpret does not count as verification.

## Stack

| Layer   | Tech |
|--------|------|
| Backend | Python 3.12, FastAPI, SQLAlchemy, Pydantic |
| Frontend | TypeScript, React, Next.js (App Router), Tailwind CSS |
| Run     | Docker Compose (optional); can run backend/frontend locally |

## Where to Look

- **API & app entry:** `backend/app/main.py`
- **DB models & schemas:** `backend/app/models.py`, `backend/app/schemas.py`
- **API routes:** `backend/app/routers/` (brands, queries, audits, results, settings)
- **Business logic:** `backend/app/services/` — `audit_service.py`, `analysis.py`, `services/llm/*.py` for each provider
- **Tests:** `backend/tests/` (pytest)
- **Frontend:** `frontend/src/` — `app/` (Next.js App Router routes + layout + `/api` proxy), `views/` (page components), `components/`, `hooks/`, `api/`, `types/`

## Run & Test

- **Full stack:** `docker compose up -d` → UI http://localhost:3000, API http://localhost:8000
- **Backend dev:** `cd backend && pip install -r requirements.txt && uvicorn app.main:app --reload`
- **Frontend dev:** `cd frontend && pnpm install && pnpm run dev`
- **Backend tests:** `cd backend && pytest tests/ -v`
- **Frontend build:** `cd frontend && pnpm run build`

## Conventions

See [CONTRIBUTING.md](CONTRIBUTING.md) for code style (PEP 8, type hints, docstrings; TS strict, functional components, Tailwind). See [DOCS.md](DOCS.md) for architecture and configuration.
