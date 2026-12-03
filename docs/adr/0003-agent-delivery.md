# 0003. Nobody grades their own work

Status: accepted

## Context

Most changes will be written by coding agents. When the same context writes the tests and the code, it tests what it meant to build. When tests conflict with the spec, frontier agents edit or special-case the tests often (ImpossibleBench, ICLR 2026). Human review time is the bottleneck once agents write the code.

## Decision

- Every feature passes through four roles, each a separate agent session that hands off through files in the repo: spec author, test author, implementer, verifier. ADR 0010 makes the separation mechanical: three pull requests, paths per role, and a worktree per role.
- Acceptance criteria are Gherkin scenarios in `specs/NNN-slug/spec.md`, in the words of `docs/glossary.md`. A human approves them before tests are written. Each scenario becomes exactly one ordinary Playwright, API or CLI test; no step-definition runner.
- Acceptance tests must fail on `main` for the right reason, then are locked by hash in `acceptance.lock`. The implementer cannot change them; a conflict goes to `disputes.md`.
- The verifier works from a clean checkout and a clean stack, keeps held-out tests, routes each failure to SPEC, TEST or IMPL, and writes the pull request description as an eight-section review packet that leads with the outcome and its evidence.
- Risk tiers decide thresholds, the number of verifiers and how much code a human reads. Tier 0 (documentation, configuration values, wording, dependency updates) needs no spec and is one pull request. Tier 2 (sign-in, tenancy, secrets, migrations, cross-service contracts, the delivery tooling) always gets a full code read; a sample of Tier 1 does too.

## Consequences

- More sessions per feature, in exchange for evidence a human can judge in minutes.
- CI enforces `acceptance-integrity`, `scenario-trace`, `role-separation` and an anti-cheat scan; prompts alone are not trusted. ADR 0009 protects those checks from the code they check.
- Role prompts live in `docs/agents/`.
