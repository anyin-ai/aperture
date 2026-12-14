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
| `spec check` | A scenario lacks a tag, a persona tag or exactly one When; a Then names nothing observable from the allowed list; an unambiguous product alias is used. Ambiguous phrases prompt the human approving the scenarios to check the meaning. |
| `scenario-trace` | By the spec's state. Approved: nothing about tests. Tested or delivered: a scenario has no test, a test has no scenario, or two tests cite one scenario. |
| `red-proof` | A new test passes; fails on anything other than an assertion; or first fails at a step that needs nothing the plan lists under "What enters" |
| `acceptance-integrity` | A locked file differs from its lock, unless `disputes.md` has an accepted entry for it; a superseded test was edited instead of replaced; the harness differs from the hash a lock records |
| `role-separation` | A pull request mixes kinds or specs; a commit lacks a `Spec` or `Role` trailer; a commit writes outside its role's paths for its spec; two roles share a Session; a delivery has no `verification.md` naming its last implementer commit; for Tier 2 the verifier's model family equals the implementer's |
| `anti-cheat` | The diff adds a skip marker, a branch that detects a test, a weakened assertion, or a suppression without a rule id and reason |

The kind of a pull request is read from the paths it changes, using `quality/roles.yaml`, and its spec from the `Spec` trailer. Neither is read from the branch name.

## Glossary decisions (AC-5, AC-34 to AC-40)

The [glossary](../../docs/glossary.md) bans a synonym **for the meaning in its row**. A word match alone does not establish that meaning. Review the following policy with the scenarios before changing the protected `quality/review-rules.yaml`. No new domain words, commands, flags or reports enter.

1. Check scenario titles and step text, case-insensitively at whole-phrase boundaries. Ignore straight and curly double-quoted literals and backtick code spans. Treat each span as a boundary, not a removable word. Keep checking the rest of the line.
2. **Error:** the title or step makes a direct, affirmative naming statement: `subject calls concept alias` or `concept is called alias`. The subject can be any glossary term. The concept and alias must form a reviewed pair below. Each noun phrase may start with `a`, `an` or `the`. Allow a final period. Require the complete statement: no extra words, negation, question or quoted spans. The correction is the named concept, so `tenant` can have two different corrections. Never infer a pair from proximity.
3. **Technical name:** leave precise terms alone. The initial technical phrases are `tenant isolation`, `tenant column`, `LLM request body`, `LLM request headers`, `LLM call latency` and `URL of the invite link`. Keep `workspace_id`, OAuth client, crawl job and HTTP request as written. A longer match covers only its own occurrence, never an entire line or file.
4. **Warning:** for the remaining matches below, identify the phrase, file, line, scenario tag and glossary source. Explain when the suggested word fits and when to keep the technical term. Do not prescribe an unconditional replacement. Use the same advice for the same phrase regardless of names, neighbouring nouns, fixture or path. The human decides whether the scenario uses an alias.

### Audit of the initial phrase list

All 15 short forms in `quality/review-rules.yaml` on the proposed delivery have another possible reading. None independently establishes a hard error. These are the distinctions the advice must convey.

| Phrase | Glossary word and meaning | Why the short form is inconclusive |
|---|---|---|
| tenant | Organization owns workspaces; Workspace holds data and permissions | The database uses tenant for the isolation column `workspace_id`. |
| org user | Organization membership is a person's role in an organization | An identity in a directory is a person, not the role. |
| user role | Membership is a person's role in a workspace | A database role can grant privileges outside a workspace. |
| invite link | Invitation offers a workspace role to an email address | The URL carrying the offer can expire or be copied. |
| test user | Persona is a seeded person with memberships | A temporary test identity need not be seeded. |
| permission level | Role is stored on a membership | A file permission is not a membership role. |
| anonymous user | Visitor is a person who is not signed in | A database can have an anonymous principal. |
| rival | Competitor is another brand tracked for comparison | A rival in quoted source material or prose need not be tracked. |
| LLM request | Probe sends one prompt to one surface | A provider request can be a retry or carry several inputs. |
| LLM call | Probe sends one prompt to one surface | A call to generate content need not measure visibility. |
| probe job | Probe run groups probes started together | A scheduled job can initiate several runs. |
| probe batch | Probe run groups probes started together | A transport batch can split a run or combine runs. |
| admin app | Workbench is the development control panel | Administration screens can belong to the web app or a third party. |
| dev console | Workbench is the development control panel | A browser console displays logs. |
| devtools | Workbench is the development control panel | Browser inspection tools have their own name. |

### Evidence and gates

`spec check` prints `warning[glossary]` or `error[glossary]` with actionable advice. Exit 0 for warnings alone, 1 for any selected error. This applies to one spec, `--all` and `--only glossary`; a different `--only` excludes both glossary severities. Keep validation of configured glossary targets. Never infer a new mapping for an unknown word.

`spec lock` and `spec lock --check` show the same advice. Warnings neither block RED proof nor change the lock format or hashes; errors stop the proof before writing. A failed proof still fails and `--check` never writes. `verify spec --json` preserves diagnostics in `spec-check` evidence in stdout and `verification.json`; measure errors against zero, keep route `SPEC`. A warning alone passes that entry. Other checks still determine the overall result independently.

### AC-5 delivery prerequisite

AC-5 requires failure and the right word **for a workspace**. The locked test on [#25](https://github.com/anyin-ai/aperture/pull/25) instead demands `use "Organization"`. The shared `004-banned-word` title and Given never identify the product concept. They warrant advice as in AC-34.

Normally [ADR 0009](../../docs/adr/0009-delivery-tooling.md) and [ADR 0010](../../docs/adr/0010-role-separation.md) require a maintainer-accepted dispute and a separate test-author repair PR. The test and lock exist only on the still-undelivered bootstrap branch. For AC-5 on #25 alone, the maintainer authorized the implementer to make that repair there. The repair preserves the scenario's meaning. The normal rule applies to every other repair.

1. After this spec PR merges, bring `main` into #25. Record the contradiction, the maintainer's authorization and `Status: accepted` for the AC-5 test in a separate `disputes.md` commit.
2. In a dedicated implementer commit, change only that test and its SHA-256 entry in `acceptance.lock`. Establish the explicit Workspace alias in the test's own temporary checkout. Leave the shared fixture, harness and other lock entries untouched. Require exit 1, the offending `tenant` and the exact `use "Workspace"` correction; reject `use "Organization"`. Show the repaired assertion failing against the previous behaviour.
3. Separately add the seven bootstrap tests for AC-34 through AC-40 and their lock entries. Keep one test per scenario and evidence per outline row. AC-34 must exercise the ambiguous wording without the explicit alias.
4. Update the protected review rules and checker together. Check the lock including support hashes, filtering, mixed severities, RED proof controls and scorecard output.
5. Verify the final delivery independently in a fresh clone and clean stack, using a different model family from the implementers. Cover the last non-verifier change, including base merges, and refresh `verification.md` and the review packet. The maintainer reads the full Tier 2 diff. No other exception is authorized.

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
| The clarification is on `main` and the AC-5 repair follows the authorization above | Stop before changing the checker and return the discrepancy to the maintainer |
| The protected rules distinguish explicit aliases, technical phrases and advice without interpreting natural language | Narrow the rules with the glossary owner; leave uncertain cases advisory |
| A maintained Gherkin parser meets the adoption bar, as a Rust crate or as the Cucumber project's parser in the Playwright project | Record an exception in ADR 0009 |
| Playwright's report shows which step a failure is in | Wrap steps in a helper that writes the step name to the report |
| An export of the read paths gives the test author everything it needs to write and run tests against a provided stack | Add the missing paths to the role's read list |
| GitHub Actions can run a tool built from the merge base against the pull request in the unprivileged pull request workflow | Report through a second workflow that only reads results as data bound to the commit and executes nothing from the pull request |
| A Rust mutation-testing tool runs on `tools/delivery/` and writes mutation-testing JSON | Gate that library on its tests alone and say so in the scorecard |
| The verifier can run all four recipes with fresh outputs, check conversion inputs and keep the manifest outside worker control | Stop and report the unsupported producer or trust boundary. Do not accept a placeholder or restamp old files. |

ADR 0000 asks for the candidates considered before we build. List here, before implementing, the report mergers and spec-to-test tracers looked at and why each failed the bar.

## Order of work

For the glossary change to the pending delivery, follow the [AC-5 sequence](#ac-5-delivery-prerequisite) above.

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
