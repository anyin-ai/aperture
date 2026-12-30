# 0004. Evidence, not gut feeling

Status: accepted. [0014](0014-delivery-checks.md) amends report handling on approval.

## Context

The verifier needs something better than its own opinion to grade against, and agents need numbers to improve against. A boundary that is only a convention does not survive hundreds of agent-written pull requests.

## Decision

- Every check writes a standard machine-readable report: JUnit XML, SARIF, mutation-testing JSON, k6 or eval summaries.
- Under 0014 native reports and required job results replace `aperture dev verify --json` and `verification.json`. The verifier links them in the packet with status, metric, threshold, evidence, rerun command and failure route. Human judgments are labelled separately.
- Thresholds live in `quality/thresholds.yaml` per risk tier. Only humans change them, through an ADR. Mutation score on changed lines is the test-quality gate (70% Tier 1, 85% Tier 2 to start, then ratchet). Coverage is reported, never gated.
- Twenty verification layers, from lint and types through database, events, workflows, authorization, contracts, acceptance, observability, performance, AI evals and deploy configuration, to test quality. Each milestone switches on the layers its code needs.
- Design principles are executable checks: tenant columns and schema grants (pgTAP), dependency direction (Spring Modulith, ArchUnit, import-linter, go-arch-lint, dependency-cruiser, Bazel `visibility`), no auth-mode switch in services (Semgrep), contract compatibility (oasdiff, buf breaking), workflow determinism (Temporal replay). Comment policy follows `AGENTS.md`, ‘Comments Explain, Never Excuse’.

## Consequences

- Automate observable properties. Reading code for intent remains a human responsibility.
- Flaky tests are quarantined with an issue, never retried silently.
- `AGENTS.md` is checked too: cited paths must exist, every deployable has one, and a nested file that only lists a directory fails.
