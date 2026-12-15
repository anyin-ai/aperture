# 001. Delivery tooling: plan

## What enters

The container and service exclusions below describe the product stack. For development and CI only, `aperture dev spec lock`, `aperture dev spec lock --check` and `red-proof` use disposable execution environments outside the checkout writer's control. The first supported assertion exercises a CLI command. [Sign-in qualification](#sign-in-qualification) is a prerequisite for requiring the check on spec 002.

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
| `red-proof` | A new case passes, fails outside an assertion or first fails at a step that needs nothing listed under "What enters". Also fails if the submitted assertion cannot be run and verified under [trusted RED execution](#trusted-red-execution). |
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

## Trusted RED execution

### Local lock and independent check

`spec lock` in a full checkout or a test author's export runs ordinary Playwright tests, including their permitted support files, as untrusted candidates. Apply the existing assertion and earlier-step rules. On success write the deterministic lock and say “local lock; binding check required”. AC-8 still exits 0: a self-contained test can supply literal output without a product launcher. No special case for a fixture. In an export verify the staged executable against the protected preparation record when supplied. Expose no implementation history. `spec check` needs no executable; refuse `--check` in an export.

Full `--check` needs a clean committed subject and a controller independent of that checkout. Validate every lock field without writing, check eligibility before discovery, then provision the base product and runner. A local result is diagnostic. CI repeats the check from the event head and its actual merge base using a workflow and check identity the pull request cannot replace. Use the base's approved spec, plan, policy, harness, explicit configuration, dependencies and tools. Never import a local verdict or a scorecard as proof. Return status 1 and a specific reason for any unsupported, unverified or passing case.

### Seal what the runner reads

For generation capture the permitted local edits once. For checking take test files, support data and the lock from the committed head. Reject incomplete inputs, links, aliases and unlisted files. Use a protected recipe to place the complete execution tree, including modules, support files and executable, in a disposable [read-only image](https://docs.docker.com/engine/storage/drivers/). Verify the inventory and digests against the captured inputs before discovery. Pin the resulting image ID. Trace, transform, load, execute and build or compare the lock from those same sealed bytes. Keep them sealed until every process exits.

Neither the worker nor the checkout writer may replace a staged file, rename a parent, modify backing storage or shadow an input through a mount, module lookup or cache. No live checkout binds, even read-only. Recheck persistent source drift before publishing a lock atomically. In AC-48 and AC-51 restore the original checkout before the final comparison. In AC-54 leave the checkout alone and independently observe the attempted write and actual staged read.

Trust the protected controller, base product, pinned runtime, [Docker daemon and kernel](https://docs.docker.com/engine/security/). Use a separately administered local environment or an independent CI host. A writer with the controller's privileges or access to its daemon is not isolated. If separation cannot be established, report “isolation unavailable” before execution and leave any existing lock alone.

Start a fresh non-root instance per case with read-only root and inputs, private bounded scratch, no host directories, daemon socket, credentials or CI command files. No network for the first CLI form. Separate candidate and binding runs completely. The controller creates, inspects and disposes of instances and captures their bounded event stream and completion directly, separately from logs.

### First stage: an ordinary CLI test

Use the pinned TypeScript parser without loading submitted modules. The protected base supplies one fixed source form for a simple scenario. Match the entire UTF-8 file byte for byte except for canonical literal slots checked against the approved scenario and plan. Include the exact imports, bindings, step order, attachments and matcher sites. Reject parse errors, extra syntax, helpers, hooks, configuration overrides, retries and additional executable inputs. Run the admitted submitted file itself, never a generated replacement or a translation of Gherkin steps.

- One static title starts with the scenario tag. The existing step helpers mark the approved text. Given checks that `aperture dev --help` exits 0. When calls `aperture` with `dev` and one approved, side-effect-free lowercase ASCII verb. The quoted command must match a CLI code span under “What enters”.
- Then compares the returned status to 0 with Playwright's `toBe`. And compares stdout to the one approved line plus LF. Both observations must be explicit in the scenario. Attach each command result before comparing it.
- AC-50 uses a new example: `aperture dev frobnicate` should exit 0 and print `frobnicated` plus LF. The base returns status 2 with the unknown-command diagnostic for that verb. The submitted status comparison fails first; the later output comparison need not run. In AC-49 use working protected tooling so the literal output in AC-8 fails eligibility rather than failing to start.

### Evidence for each attempt

1. The controller records the run, attempt, instance, head, base and input, product, runner and grader digests outside the lock. Match the exact scenario and lock inventory to the executed file hashes, titles and rows. A repeated check gets a fresh execution ID. Delivery retrieves the protected CI proof for the merged test revision and verifies its identity, input digests and proven base. Missing or mismatched evidence cannot authorize reuse.
2. A protected [Playwright reporter](https://playwright.dev/docs/api/class-reporter) must show earlier steps passing and the actual failed `expect` under the first step needing the feature. Correlate its [location, parent and error](https://playwright.dev/docs/api/class-teststep) with the terminal case failure. Expected values come from admitted literals, observations from that case's [attachments](https://playwright.dev/docs/api/class-testinfo#test-info-attach). Require agreement. An attachment, error message or independent CLI replay cannot replace the matcher event.
3. Require normal runner completion consistent with every case. Only status 0 or the approved unknown-command response qualifies as a product result in this form. Reject launch errors, signals, missing or extra results, skips, duplicates, replay, contradictory evidence and teardown failures. Exercise CI attempts through local workflow fixtures. Check runtime records independently of worker claims.

### Sign-in qualification

The CLI stage is for rehearsal, not general activation. Before requiring `red-proof` for [spec 002](../002-sign-in/spec.md), qualify all of the following against the same trust boundary on a protected base. Unsupported cases block delivery; deferring activation grants no exemption.

- **Browser and Outline.** Admit an ordinary [parameterized Playwright test](https://playwright.dev/docs/test-parameterize) with one static ordered table matching all seven approved persona and email pairs. Require one test for AC-1 and one completed case per spec, scenario, mode and one-based row. Rehearse seven qualifying RED results and seven GREEN results from the same locked test. Reject missing, duplicate and wrong-mode rows. Use a fresh [browser context](https://playwright.dev/docs/browser-contexts) per row, sandboxed version-matched [Chromium](https://playwright.dev/docs/docker/), and only the real disposable stack's edge on an isolated network. Cover the switcher, root and status page (AC-2, AC-3, AC-10). Use test mode for 002; respect the switcher's test-only tag.
- **API and session.** Exercise visitor and signed-in requests through the edge and sign-out in the same browser session (AC-4 to AC-6). Keep control evidence separate from product assertions.
- **CLI and stack.** Qualify login, identity, logout and refusal with private per-case state and positive controls for absence (AC-7 to AC-9). For AC-11 use a protected fixed invocation of the real `aperture dev status` against the dedicated Compose stack. Feed its result to the submitted assertion without granting the worker daemon access. Preserve both replacements of spec 000 tests.

A missing switcher, click timeout or failed setup is not an assertion. If the base cannot reach a qualifying assertion, stop. Any new prerequisite or observation needs separate human approval in spec 002 before tests change. Do not silently add an assertion, simulate sign-in or credit a separate replay.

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
| The pinned Playwright version attributes a failed matcher to the submitted source, step and row, with the matching attachment and final result | Stop qualification. A step label alone cannot prove RED. |
| Protected workflow identity, independent storage and read-only execution hold on Linux CI and Linux/macOS hosts with matching Linux amd64 or arm64 bundles, including the export's executable | Refuse the unsupported environment. Never fall back to the host or run a macOS executable in Linux. Review any new runtime dependency against ADRs 0000 and 0008. |
| An export of the read paths gives the test author everything it needs to write and run tests against a provided stack | Add the missing paths to the role's read list |
| GitHub Actions can run a tool built from the merge base against the pull request in the unprivileged pull request workflow | Report through a second workflow that only reads results as data bound to the commit and executes nothing from the pull request |
| A Rust mutation-testing tool runs on `tools/delivery/` and writes mutation-testing JSON | Gate that library on its tests alone and say so in the scorecard |
| The verifier can run all four recipes with fresh outputs, check conversion inputs and keep the manifest outside worker control | Stop and report the unsupported producer or trust boundary. Do not accept a placeholder or restamp old files. |

ADR 0000 asks for the candidates considered before we build. List here, before implementing, the report mergers and spec-to-test tracers looked at and why each failed the bar.

## Order of work

1. The fixture specs: one good, one per failure a scenario names.
2. `spec new` and `spec check`.
3. The Playwright project and the step helper.
4. `spec lock`, sealed inputs, trusted CLI assertion execution and `acceptance-integrity`. Rehearse the check on a base containing the tooling, then qualify the remaining sign-in cases before activation.
5. `role start` and `role check`.
6. After the [fixture migration](#fixture-migration), run the verifier wrapper and validate its manifest in `verify --json` with the three adapters and the thresholds. Independently exercise all four recipes and repeat on the final verifier tip.
7. `verify --packet` and the pull request template.
8. `doctor`.
9. The CI jobs, built from the merge base.
10. Turn on branch protection and code-owner review only after the relevant tooling lands on `main`. Require the RED check for sign-in only after [sign-in qualification](#sign-in-qualification) and independent verification of the protected workflow. Keep ADR 0009's bootstrap exemptions limited to 000 and 001.
