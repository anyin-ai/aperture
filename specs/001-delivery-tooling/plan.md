# 001. Delivery tooling: plan

## What enters

| Kind | Enters |
|---|---|
| CLI | `aperture dev spec`, `role`, `verify`, `doctor`, in `apps/cli` behind the development feature that release builds compile out |
| Tests | The Playwright project in `tests/acceptance/`, with a shared helper that marks Given, When and Then steps |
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
| `spec check` | A scenario lacks a tag, a persona tag or exactly one When; a Then names nothing observable from the allowed list; a banned glossary word is used in its banned sense |
| `scenario-trace` | A scenario has no test, a test has no scenario, or a tag is cited twice |
| `red-proof` | A new test passes, or fails outside a Then step |
| `acceptance-integrity` | A locked file differs from its lock, except tests of scenarios the spec lists under Supersedes |
| `role-separation` | A pull request mixes kinds; a commit lacks a Role; a commit writes outside its role's paths; two roles share a Session; an implementer commit follows the final `verification.md`; for Tier 2 the verifier's model family equals the implementer's |
| `anti-cheat` | The diff adds a skip marker, a branch that detects a test, a weakened assertion, or a suppression without a rule id and reason |

The kind of a pull request is read from the paths it changes, using `quality/roles.yaml`, never from its branch name.

## Report adapters

`verify` reads each tool's native report: JUnit XML, SARIF, mutation-testing JSON. One small adapter per format. A check that cannot write one of these does not count.

## Thresholds to start with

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
| A sparse worktree leaves evidence when it is widened | Record the sparse set at `role start` and compare at `role check` |
| GitHub Actions can run a tool built from the merge base against the pull request without exposing secrets to forks | Run the checks in a second workflow triggered on completion |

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
