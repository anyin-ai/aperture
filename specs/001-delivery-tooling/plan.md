# 001. Delivery tooling: plan

## What enters

| Kind | Enters |
|---|---|
| Checks | The library in `tools/delivery/`, a protected path |
| Reports | A local `verifier wrapper` around existing recipes, a producer manifest and `report_set` in the scorecard. `aperture dev verify spec` validates the selected run in text, JSON and packet modes. |
| CLI | `aperture dev spec`, `role`, `verify`, `doctor`, in `apps/cli` behind the development feature that release builds compile out. They only call the library. |
| Tests | The Playwright project in `tests/acceptance/`, with the shared harness in `tests/acceptance/_harness/` that marks Given, When and Then steps. The test author reads it and may not change it. |
| Quality files | `quality/thresholds.yaml`, `quality/dependencies.yaml`, `quality/review-rules.yaml` |
| CI | `scenario-trace`, `acceptance-integrity`, `red-proof`, `anti-cheat`, `role-separation`. Each job checks out the merge base, builds the CLI there and runs it against the pull request. |
| GitHub | `.github/pull_request_template.md` with the eight sections |

No new CLI command, flag, CI job, container, service, public API or database schema. The local evidence format changes as described below.

## Files the commands read and write

| File | Written by | Read by |
|---|---|---|
| `specs/NNN-slug/spec.md`, `plan.md` | `spec new` (template), the spec author | `spec check` |
| `specs/NNN-slug/acceptance.lock` | `spec lock` | `spec check`, `acceptance-integrity` |
| `quality/roles.yaml` | The maintainer | `role start`, `role check` |
| `quality/thresholds.yaml` | The maintainer | `verify` |
| Local run manifest | The verifier wrapper | `verify spec`, including `--reports` |
| `verification.json` | `verify spec` on each invocation | The verifier. `--packet` renders the newly computed scorecard. |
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

### Binding reports to a checkout

For AC-41 through AC-47, a passing card for A is never evidence for B. Removing a cached card cannot fix stale raw reports. The verifier wrapper starts the tools; the scorecard reader cannot create or repair their provenance.

**Start before execution.** Resolve the spec folder, canonical output root, full clean source HEAD and merge base. Serialize writers for the root, invalidate its active record before starting, and allocate a fresh run ID and empty directory. Check each producer's actual checkout before and after it runs, including separate clones. Record the scope and diff used. A grader built at the merge base has a different identity from the source under test.

| Inputs inside this run, including nested files | Existing recipe and origin check |
|---|---|
| `acceptance/**/*.xml` | Direct Playwright JUnit to this run. Include delivered replacement tests. Keep pending diagnostics separate from required results. |
| `unit/**/*.xml` | Run Bazel against the declared scope with isolated test outputs and test-result reuse disabled. Take only that invocation's XML, never a shared historical test log tree. |
| `sarif/**/*.sarif`, `sarif/**/*.json` | Run Clippy with its JSON stream through `clippy-sarif` and ESLint with its SARIF formatter. Include reports with zero findings. |
| `mutation/**/*.json` | Run cargo-mutants against the pinned diff and convert only this run's outcomes to mutation-testing JSON, preserving locations and statuses. |

**Publish once.** Record the producer, version, run ID, source, base, scope, completion and result. For each file record its check, producer, unique relative path and SHA-256 of the exact bytes. Bind intermediate streams, diffs and outcomes to their producer at creation and verify their digests before conversion. Keep intermediates outside the adapter directories. Never stamp an existing directory with today's HEAD.

Publish one versioned manifest atomically, last, in verifier-controlled local state outside the reports tree, keyed by worktree and canonical root. It names the active run. A crash, incomplete scope, missing output, changed checkout or unbound intermediate leaves no active run. A completed check that found failures supplies failing evidence. Do not delete, import or select loose files or previous generations. A digest cannot authenticate a writer who can replace both record and files.

**Read the selected run.** Use the repository's `reports/` by default; resolve an explicit `--reports` from the invocation directory. Require the exact root, spec, run, producer identities, HEAD and resolved base. Compare every matching file in that generation against the manifest in both directions. Reject missing or extra candidates, duplicate or escaping paths, symlinks, read errors, malformed records and inconsistent producer identities. Hash and parse the same bytes. Serialize final validation and publication with producer invalidation. Publish a passing scorecard or packet only if the active record and checkout remain unchanged through publication. Never fall back to another run or a cached `verification.json`.

**Report the outcome.** Keep all ten ordered checks, existing entry fields and thresholds. On valid binding, `report_set` identifies the run, commit, base, producers, paths and digests. Keep the approved-spec skip for absent reports; validate every supplied input, including a mutation-only run for an approved spec. Missing required reports for tested or delivered specs still fail. A binding failure invalidates the run: fail its report-backed entries with route `IMPL`, the reason, affected path or root, expected and observed identity where available, and the exact wrapper rerun. Keep live checks, including anti-cheat and dependency findings. Exit 1. JSON output matches the atomically replaced card. Packet mode prints a diagnostic instead of a passing packet.

**After the verifier commit.** `verification.md` names the verified change A under [ADR 0010](../../docs/adr/0010-role-separation.md). Even adding only verifier files at B can change which tests are required. Run the wrapper again on clean B and render without another tracked commit. Section 8 names A separately from B and B's run. A waived bootstrap RED proof is `skip`, with the reason in section 6. A lock alone does not establish a proof. Say “none” only when nothing was skipped, waived or otherwise unverified. The exemption applies to the actual bootstrap specs, not a fixture sharing their numeric prefix.

### Fixture migration

Only after this amendment merges into `main`, the maintainer authorizes a one-time migration on the still-undelivered [#25](https://github.com/anyin-ai/aperture/pull/25): change `tests/acceptance/001-delivery-tooling/checkout.ts` and only its matching `support` SHA-256 in `specs/001-delivery-tooling/acceptance.lock` in a dedicated commit. This permission covers no existing test, native sample, cached fixture, shared harness, other hash or proof waiver.

The fixture checkout gets its Git identity after setup. Have a fixture producer emit deterministic reports and independent digests after the intended source commit, before verification. Never regenerate them on read or after deliberate tampering. Preserve AC-18's entries, AC-19's real below-threshold result, AC-20's two survivors, AC-21's complete non-waived packet, AC-22's live finding and AC-27's replacement evidence. Keep new bootstrap tests and their new lock entries separate from the migration. No product branch may detect a fixture.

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
| The verifier can run all four recipes with fresh outputs, check conversion inputs and keep the manifest outside worker control | Stop and report the unsupported producer or trust boundary. Do not accept a placeholder or restamp old files. |

ADR 0000 asks for the candidates considered before we build. List here, before implementing, the report mergers and spec-to-test tracers looked at and why each failed the bar.

## Order of work

1. The fixture specs: one good, one per failure a scenario names.
2. `spec new` and `spec check`.
3. The Playwright project and the step helper.
4. `spec lock`, the RED proof, `acceptance-integrity`.
5. `role start` and `role check`.
6. After the [fixture migration](#fixture-migration), run the verifier wrapper and validate its manifest in `verify --json` with the three adapters and the thresholds. Independently exercise all four recipes and repeat on the final verifier tip.
7. `verify --packet` and the pull request template.
8. `doctor`.
9. The CI jobs, built from the merge base.
10. Turn on branch protection: required checks and code-owner review.
