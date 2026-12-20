# 0003. Nobody grades their own work

Status: accepted. [0014](0014-delivery-checks.md) amends the test baseline and CI checks on approval.

## Context

Most changes will be written by coding agents. When the same context writes the tests and the code, it tests what it meant to build. When tests conflict with the spec, frontier agents edit or special-case the tests often (ImpossibleBench, ICLR 2026). Human review time is the bottleneck once agents write the code.

## Decision

- Every feature passes through four roles, each a separate agent session that hands off through files in the repo: spec author, test author, implementer, verifier. ADR 0010 makes the separation mechanical: three pull requests, paths per role, and a worktree per role.
- Acceptance criteria are Gherkin scenarios in `specs/NNN-slug/spec.md`, in the words of `docs/glossary.md`. A human approves them before tests are written. Each scenario becomes exactly one ordinary Playwright, API or CLI test; no step-definition runner.
- Acceptance tests must fail on the trusted pre-feature base for the right reason. Under 0014 the reviewed Git tree replaces `acceptance.lock`. The implementer cannot change it; a conflict goes to `disputes.md`.
- The verifier works from a clean checkout and a clean stack, keeps held-out tests, routes each failure to SPEC, TEST or IMPL, and writes the pull request description as an eight-section review packet that leads with the outcome and its evidence.
- Risk tiers decide thresholds, the number of verifiers and how much code a human reads. Tier 0 (documentation, configuration values, wording, dependency updates) needs no spec and is one pull request. Tier 2 (sign-in, tenancy, secrets, migrations, cross-service contracts, the delivery tooling) always gets a full code read; a sample of Tier 1 does too.

## Consequences

- More sessions per feature, in exchange for evidence a human can judge in minutes.
- Under 0014 CI checks trace, role and path integrity, RED and freshness. The verifier reviews possible cheating against the diff and execution evidence. The owner protects the grader.
- Role prompts live in `docs/agents/`.
