# 0009. Delivery tooling is ours, and it is protected

Status: accepted

## Context

ADR 0003 and ADR 0004 describe a delivery pipeline: scenarios, locked acceptance tests, a scorecard, a review packet. The commands and checks that enforce it do not exist in any tool we could adopt, so we build them, which ADR 0000 only allows with an ADR. Four problems came with the first design:

- The tooling lives in the repository the implementer edits. "Read-only" was a CI check, and the check itself was editable.
- The first spec had to be delivered through a pipeline that the first spec creates.
- "Fails inside a Then" could not be met by a feature whose setup needs the feature, and could be met by a harness error.
- Locked tests could never change, although a later spec will legitimately change behavior an earlier test asserts, and a faulty test must be repairable.

## Decision

**What we build.** `aperture dev spec` (new, check, lock), `aperture dev verify` (merge reports, apply thresholds, render the packet), `aperture dev role` (start, check), and the CI checks `scenario-trace`, `acceptance-integrity`, the RED proof and the anti-cheat scan. Parsing, report formats and test running stay adopted: a Gherkin parser, JUnit XML, SARIF, mutation-testing JSON, Playwright.

**Where it lives.** The checks are a library in `tools/delivery/`, separate from product code. The `aperture dev` commands only call it. The shared acceptance-test harness lives in `tests/acceptance/_harness/`.

**The grader is protected from the graded.**

- CI builds and runs the tooling from the merge base, never from the pull request under test.
- Pull request code runs only in the unprivileged pull request workflow: read-only, no secrets. A privileged workflow, if one is ever needed for reporting, consumes results as data bound to the exact commit and executes nothing from the pull request.
- Protected paths need the maintainer's approval through `.github/CODEOWNERS`: `AGENTS.md`, `quality/`, `.github/`, `docs/agents/`, `docs/adr/`, `docs/glossary.md`, `tools/delivery/`, `tests/acceptance/` and the locks.
- A pull request that touches a protected path is routed to a human, whatever its tier.
- A required check is switched on only after its implementation is on `main`.

**Bootstrap exemption.** Specs 000 (boot) and 001 (delivery tooling) are exempt from the RED gate and are read in full by a human, because the pipeline cannot grade the code that creates it. Nothing else is exempt: each still gets acceptance tests, a separate verifier session and a `verification.md`. In these two specs the implementer also writes the acceptance tests and creates the protected files their plans name (the CI workflow, the files in `quality/`, `tools/delivery/`, the test harness), because no test author can run anything yet and nothing protected exists. The maintainer reads every one of those files. No later spec may claim this exemption.

**RED, made mechanical.** A new acceptance test is proven RED when all three hold:

1. It fails on an assertion about the expected observation. A thrown error, a timeout outside an assertion or a harness failure is not RED.
2. The first failing step is one that needs something this spec adds: an operation, command or screen the plan lists under "What enters".
3. Every step before it passed.

A scenario that asserts an absence (no control, a 404, a non-zero exit) also asserts a positive control, so it cannot pass on a product that has nothing. Acceptance tests mark their Given, When and Then steps so the report shows which step failed.

**Who can prove RED.** Only a protected execution of the submitted assertion against the independently provisioned base product can establish those three facts. The merge base controls the executable form of the test, its dependencies, the runner and the grader. Admit the entire submitted file before discovery, allowing only data approved by the scenario and plan to vary. Run that very file as an ordinary Playwright test. Require evidence from this execution of the earlier steps, the failing comparison and the completed case. Unsupported tests and incomplete evidence fail the check.

Seal every input, including staged support files, beyond the authority of both the checkout writer and the test process from discovery until all processes exit. A file can be changed, read and restored between two equal hashes. A read-only view of a writable backing file has the same problem.

Playwright runs arbitrary test code. Docker isolates a process but cannot establish what it asserted. Signing a worker report identifies its producer; repeating a command observes the product. Neither proves that the submitted matcher ran. We therefore build only the admission and evidence rules described in [Spec 001](../../specs/001-delivery-tooling/plan.md#trusted-red-execution), using existing parsers, Playwright and an independently controlled runtime. This limits the tests we can grade. Qualify the CLI first; require coverage of the whole sign-in spec before activating its gate. An unsupported case blocks the test pull request, even during rollout.

**The lock.** `acceptance.lock` records, per test file, its hash, and once per spec: the candidate base commit, the hash of the shared harness and the test runner version. Local generation produces a candidate, never merge authority. CI checks the lock independently and proves RED in the test pull request. It is proven again only if the delivery starts from a base where the harness or a file the tests read has changed.

**Other gates.**

- The flake run (new tests repeated) happens at GREEN, by the verifier.
- The mutation threshold applies to domain and application packages, and only from ten mutants. Below that the survivors are listed for the verifier to judge.
- `verify --packet` renders. Mapping diff hunks to scenarios is the verifier's judgment, written in `verification.md` and labelled as judgment.

**Changing a locked test.** Two paths, and no other:

- *Superseding.* A new spec lists the scenarios it supersedes. Its test pull request adds the replacement tests as new files and its lock records which earlier tests they retire. Nobody edits the earlier tests. They stay active until the new spec is delivered; from that merge on, the runner skips them and runs the replacements.
- *Repair.* A test that contradicts its own unchanged scenario is recorded in `specs/<spec>/disputes.md`. An entry marked `Status: accepted` by the maintainer authorizes the repair: `acceptance-integrity` treats it as a maintainer-reviewed waiver for that disputed test. The test author then opens a repair pull request that cites the entry, changes only that test, proves RED again and rewrites `acceptance.lock`; rewriting `acceptance.lock` and re-proving RED on the repair pull request are verified by the human reviewer rather than enforced as a failure by `aperture dev spec check`.

`acceptance-integrity` accepts exactly these two changes.

## Alternatives considered

- **Step-definition runners** (the Cucumber family). Rejected in ADR 0003: a step definition is where a scenario passes while asserting nothing.
- **A spec toolkit for the folder layout only.** We keep the `specs/NNN-slug/` layout. A layout enforces nothing.
- **Trusting role prompts.** Rejected: prompts are requests. ADR 0010 covers what is enforced.
- **"Every Given passes and the failure is inside a Then."** The first RED rule. Rejected after review: it deadlocks the first slice of any feature and accepts a harness error inside a Then.

No maintained tool was found that merges JUnit, SARIF and mutation reports against per-tier thresholds with a route per failure, or that ties one Gherkin scenario to exactly one test. Spec 001's plan records the candidates looked at, as ADR 0000 requires.

## Consequences

- The tooling is Tier 2 by definition: a change to it always gets a human code read.
- Until spec 001 is delivered, the gates are followed by hand and checked by the maintainer.
- Code-owner approval binds an agent only when the agent is not the maintainer. Agents therefore act as a GitHub App (ADR 0010).
