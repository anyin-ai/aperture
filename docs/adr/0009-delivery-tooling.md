# 0009. Delivery tooling is ours, and it is protected

Status: accepted

## Context

ADR 0003 and ADR 0004 describe a delivery pipeline: scenarios, locked acceptance tests, a scorecard, a review packet. The commands and checks that enforce it do not exist in any tool we could adopt, so we build them, which ADR 0000 only allows with an ADR. Three problems came with the first design:

- The tooling lives in the repository the implementer edits. "Read-only" was a CI check, and the check itself was editable.
- The first spec had to be delivered through a pipeline that the first spec creates, and on an empty `main` every test fails with a setup error, not an assertion.
- Locked tests could never change, although a later spec will legitimately change behavior an earlier test asserts.

## Decision

**What we build.** `aperture dev spec` (new, check, lock), `aperture dev verify` (merge reports, apply thresholds, render the packet), `aperture dev role` (start, check), and the CI checks `scenario-trace`, `acceptance-integrity`, the RED proof and the anti-cheat scan. Parsing, report formats and test running stay adopted: a Gherkin parser, JUnit XML, SARIF, mutation-testing JSON, Playwright.

**The grader is protected from the graded.**

- CI builds and runs this tooling from the merge base, never from the pull request under test.
- Protected paths need the maintainer's approval through `.github/CODEOWNERS`: `quality/`, `.github/`, `tests/acceptance/`, `specs/*/acceptance.lock`, `docs/agents/`, `AGENTS.md`, the lint and policy rules, and the tooling's own source.
- A pull request that touches a protected path is routed to a human, whatever its tier.

**Bootstrap exemption.** Specs 000 (boot) and 001 (delivery tooling) are delivered conventionally, with a full human code read, because the pipeline cannot grade the code that creates it. Spec 002 is the first through the full pipeline. No later spec may claim this exemption.

**Gates, made mechanical.**

- RED is proven only when every Given step passed and the failure is inside a Then step. Acceptance tests mark their Given, When and Then steps so this can be read from the report.
- The flake run (new tests repeated) happens at GREEN, by the verifier. Before the lock the tests fail by design.
- The lock is compared with the hash recorded when the test pull request merged, so squash and rebase do not break it.
- The mutation threshold applies to domain and application packages, and only from ten mutants. Below that the survivors are listed for the verifier to judge.
- `verify --packet` renders. Mapping diff hunks to scenarios is the verifier's judgment, written in `verification.md` and labelled as judgment.

**Changing a locked test.** A new spec lists the scenarios it supersedes under a `Supersedes` heading. The human approves that list with the new scenarios. The test author then edits the old tests and re-locks them in the new spec's test pull request, and `acceptance-integrity` accepts exactly those changes.

## Alternatives considered

- **Step-definition runners** (the Cucumber family). Rejected in ADR 0003: a step definition is where a scenario passes while asserting nothing.
- **A spec toolkit for the folder layout only.** We keep the `specs/NNN-slug/` layout. A layout enforces nothing.
- **Trusting role prompts.** Rejected: prompts are requests. ADR 0010 covers what is enforced.

No maintained tool was found that merges JUnit, SARIF and mutation reports against per-tier thresholds with a route per failure, or that ties one Gherkin scenario to exactly one test. Spec 001's plan records the candidates looked at, as ADR 0000 requires.

## Consequences

- The tooling is product-grade code that is Tier 2 by definition: a change to it always gets a human code read.
- Until spec 001 is delivered, the gates are followed by hand and checked by the maintainer.
- Branch protection must require code-owner review and the named checks, or the protection is advisory.
