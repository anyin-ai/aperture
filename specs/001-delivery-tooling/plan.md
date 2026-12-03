# 001. Delivery tooling: plan

## What enters

| Kind | Enters |
|---|---|
| Checks | The library in `tools/delivery/`, a protected path |
| CLI | `aperture dev spec`, `role`, `verify`, `doctor`, in `apps/cli` behind the development feature that release builds compile out. They only call the library. |
| Tests | The Playwright project in `tests/acceptance/`, with the shared harness in `tests/acceptance/_harness/` that marks Given, When and Then steps. The test author reads it and may not change it. |
| Quality files | `quality/thresholds.yaml`, `quality/dependencies.yaml`, `quality/review-rules.yaml` |
| CI | `scenario-trace`, `acceptance-integrity`, `red-proof`, `anti-cheat`, `role-separation`. Each job checks out the merge base, builds the CLI there and runs it against the pull request. |
| GitHub | `.github/pull_request_template.md` with the eight sections |

No container, no service change, no contract change, no schema change.

## Files the commands read and write

| File | Written by | Read by |
|---|---|---|
| `specs/NNN-slug/spec.md`, `plan.md` | `spec new` (template), the spec author | `spec check` |
| `specs/NNN-slug/acceptance.lock` | `spec lock` | `spec check`, `acceptance-integrity` |
| `quality/roles.yaml` | The maintainer | `role start`, `role check` |
| `quality/thresholds.yaml` | The maintainer | `verify` |
| `verification.json` | `verify --json` | `verify --packet`, the verifier |
| `specs/NNN-slug/verification.md` | The verifier | `verify --packet` |

## What each check decides

| Check | Fails when |
|---|---|
| `spec check` | A scenario lacks a tag, a persona tag or exactly one When; a Then names nothing observable from the allowed list; a phrase on the list of unambiguous banned phrases is used. Whether an ambiguous word is used in its banned sense is for the human who approves the scenarios. |
| `scenario-trace` | By the spec's state. Approved: nothing about tests. Tested or delivered: a scenario has no test, a test has no scenario, or two tests cite one scenario. |
| `red-proof` | A new test passes; fails on anything other than an assertion; or first fails at a step that needs nothing the plan lists under "What enters" |
| `acceptance-integrity` | A locked file differs from its lock, unless `disputes.md` has an accepted entry for it; a superseded test was edited instead of replaced; the harness differs from the hash a lock records |
| `role-separation` | A pull request mixes kinds or specs; a commit lacks a `Spec` or `Role` trailer; a commit writes outside its role's paths for its spec; two roles share a Session; a delivery has no `verification.md` naming its last implementer commit; for Tier 2 the verifier's model family equals the implementer's |
| `anti-cheat` | The diff adds a skip marker, a branch that detects a test, a weakened assertion, or a suppression without a rule id and reason |

The kind of a pull request is read from the paths it changes, using `quality/roles.yaml`, and its spec from the `Spec` trailer. Neither is read from the branch name.

## How scenarios are read

- Scenarios are the fenced `gherkin` blocks of `spec.md`, wrapped in one generated Feature per spec before parsing.
- A scenario's key is the spec's number plus its tag, so `@AC-1` may repeat across specs.
- A Scenario Outline is one scenario and one test. Each row is that key plus its row number and keeps its own evidence.
- The tags a scenario may carry are the ones the glossary lists: a persona tag, and optionally a mode tag and `@changes-seed`.
- A mode tag selects the runner's project for that way of signing in. No test carries a skip marker for a mode.

## A spec's state

| State | Recognised by | Acceptance tests |
|---|---|---|
| Approved | `spec.md`, no lock | None expected |
| Tested | `acceptance.lock` | Pending: outside the required suite |
| Delivered | `verification.md` | Required to pass. A test this spec retires is skipped from here on. |

## Report adapters

`verify` reads each tool's native report: JUnit XML, SARIF, mutation-testing JSON. One small adapter per format. A check that cannot write one of these does not count.

## Thresholds to start with

Tier 0 has no spec and no thresholds beyond the checks every pull request runs.

| Metric | Tier 1 | Tier 2 |
|---|---|---|
| Mutation score on changed lines, domain and application packages | 70% | 85% |
| Minimum mutants before the percentage applies | 10 | 10 |
| New flaky acceptance tests | 0 | 0 |
| Verifiers | 1 | 1, on another model family than the implementer |
| Human code read | 1 in 5, chosen by a hash of the pull request number | Always |

## Verify before implementing

| Claim | If false |
|---|---|
| A maintained Gherkin parser meets the adoption bar, as a Rust crate or as the Cucumber project's parser in the Playwright project | Record an exception in ADR 0009 |
| Playwright's report shows which step a failure is in | Wrap steps in a helper that writes the step name to the report |
| An export of the read paths gives the test author everything it needs to write and run tests against a provided stack | Add the missing paths to the role's read list |
| GitHub Actions can run a tool built from the merge base against the pull request in the unprivileged pull request workflow | Report through a second workflow that only reads results as data bound to the commit and executes nothing from the pull request |
| A Rust mutation-testing tool runs on `tools/delivery/` and writes mutation-testing JSON | Gate that library on its tests alone and say so in the scorecard |

ADR 0000 asks for the candidates considered before we build. List here, before implementing, the report mergers and spec-to-test tracers looked at and why each failed the bar.

## Order of work

1. The fixture specs: one good, one per failure a scenario names.
2. `spec new` and `spec check`.
3. The Playwright project and the step helper.
4. `spec lock`, the RED proof, `acceptance-integrity`.
5. `role start` and `role check`.
6. `verify --json` with the three adapters and the thresholds.
7. `verify --packet` and the pull request template.
8. `doctor`.
9. The CI jobs, built from the merge base.
10. Turn on branch protection: required checks and code-owner review.
