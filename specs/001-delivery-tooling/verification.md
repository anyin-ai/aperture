# 001. Delivery tooling: verification

Verdict: PASS
Verified: c4ea523619fcae1dc87f53c0e57f364fe3d25f3b
Required: 001-delivery-tooling

Independent Tier 2 verifier (Claude family). The implementer used `openai/gpt-6.3-astra` (gpt family). This verdict covers the candidate A only. Final-tip CI at the verifier commit B, the live merge M, owner dispatch and approval are separate later steps.

## Revisions

| Name                                                    | Commit                                                                                                                     |
| ------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| D, protected `main`                                     | `91ce9efa3cb8f9f04b0988a308acfc2527f87ba7`                                                                                 |
| A, verified change (last change outside verifier paths) | `c4ea523619fcae1dc87f53c0e57f364fe3d25f3b`, tree `0d9eae387b980b10137680eb6a0df63e827e6d35`                                |
| Pre-feature base for RED                                | `cb7f9b1da7747bef9c0ca4e2b55e123b5f67b2ef`                                                                                 |
| Merged test head                                        | `d2b96f8d3886fe5b6eeba246af4c44ad7eb75137` (pending tree `b4a7ef2cc5feba7fbafebd0e7fcd3fe6f550315b`, unchanged at D and A) |
| B, M                                                    | Not known when this file was written; B is the commit adding this file, M is GitHub's merge of D and B                     |

## Evidence per scenario

Each case ran on the candidate runner (D's 001 suite and runner files, A's `tools/delivery`) three independent times: 171/171 passed, 0 flakes. Each case also failed on the pre-feature base with its first error a failed `expect` inside the first `new:` step (57/57, checked by replaying the native blob events without candidate code).

@AC-48: passed, 4/4 rows in 3 runs; the spec PR prints "approved on merge" for 900 with exit 0, and each invalid copy names the scenario and "exactly one When", "missing @AC", "one persona" or "duplicate" with exit 1; RED valid on cb7f9b1.
@AC-49: passed, 5/5 rows in 3 runs; the original lists the four passing 900/@AC-1 cases with exit 0, and each altered discovery prints "discovery" with 900/@AC-1/2/ory, duplicate, @AC-10, 901/@AC-1/2/ory or one criterion and exit 1; RED valid.
@AC-50: passed, 6/6 rows in 3 runs; the original prints 900/@AC-1/2/ory passed, and each altered execution names the case with missing, duplicate, skipped, expected failure, retry or wrong project and exit 1; RED valid.
@AC-51: passed, 5/5 rows in 3 runs; delivery 901 is accepted, and an implementer commit X that changes and later restores each listed path is refused naming X, "implementer" and the path; reproduced on the real repository with a restored edit of tests/acceptance/001-delivery-tooling/fixture.ts on top of A; RED valid.
@AC-52: passed, 7/7 rows in 3 runs; README-only maintenance is accepted, and each violation names the offending commit and spec.md, mixed, Spec, Role, Session, family or unknown with exit 1; held-out tests add a Tier 2 family overlap on a 001 delivery; RED valid.
@AC-53: passed, 1/1 in 3 runs; the review names the base, the passing "ready" assertion and the failing "version 2" assertion in the next step, prints RED and pending on merge, exit 0; the real test PR (cb7f9b1 to d2b96f8) is accepted with 57 RED lines; RED valid.
@AC-54: passed, 6/6 rows in 3 runs; the original prints RED, and each copy names 900/@AC-1/1/test and already passed, earlier step, no assertion, timed out, setup or wrong base with exit 1; real RED evidence whose new step passed was refused with "no assertion in first new step"; RED valid.
@AC-55: passed, 1/1 in 3 runs; maintenance lists both old cases required and both new cases pending, the failed delivery names 901/@AC-2/1/test and keeps both old cases required, and the passing delivery lists both passes and both retirements on merge; RED valid.
@AC-56: passed, 4/4 rows in 3 runs; the authorized repair names the case and both revisions with exit 0, and each copy names the case and no consent, outside dispute, wrong test or regression with exit 1; RED valid.
@AC-57: passed, 3/3 rows in 3 runs; after an implementer fix, a clean sync or a test-data base update at C, the review prints "unverified" and C with exit 1, and a new verdict naming C is "verified" with exit 0; held-out test refuses a verdict naming the wrong commit; RED valid.
@AC-58: passed, 1/1 in 3 runs; the output distinguishes verified A, head B, base D, merge M, workflow W, run 71 and attempt 2 and names each producer with its native evidence; on the real repository with real reports the review prints head, base, merge, workflow, run, attempt, "acceptance run 71 success Playwright results.json" and "verified c4ea523…", exit 0; RED valid.
@AC-59: passed, 8/8 rows in 3 runs; the original credits acceptance to run 71, and each copy names acceptance with the expected and observed head, base, merge, workflow, run, attempt, producer or digest and exit 1; real-report negatives refuse a digest mismatch, a stale attempt and a moved head ref; RED valid.
@AC-60: passed, 6/6 rows in 3 runs; the first attempt credits unit with its JUnit result, and attempt 3 names unit and skipped job, cancelled job, advisory job, missing report, malformed report or failed result with exit 1; RED valid.

## Measurements

Mutation testing, standard Stryker 10.2.0 mutators, all seven changed production modules (`actions`, `baseline`, `evidence`, `history`, `reporter`, `review`, `trace`), no exclusions, all 10 discovered `*.test.mjs` files. Each mutant counted once. Stryker's in-process switch never reaches `review.mjs` or code run inside child processes (the tests start review in a stripped environment), so each of the 2,242 mutants was also applied as a physical edit to its own isolated copy (16 workers, separate temp folders) and the full unit suite run against it. A second full run of all 244 survivors, timeouts, load failures and Stryker/physical disagreements changed no outcome. Pristine controls on the worker copies: 96/96.

| Module       | Mutants   | Killed    | Timeout | Load failure | Survived | Unit score |
| ------------ | --------- | --------- | ------- | ------------ | -------- | ---------- |
| actions.mjs  | 298       | 274       | 0       | 0            | 24       | 91.95%     |
| baseline.mjs | 438       | 411       | 0       | 0            | 27       | 93.84%     |
| evidence.mjs | 234       | 214       | 1       | 1            | 18       | 91.45%     |
| history.mjs  | 568       | 518       | 0       | 0            | 50       | 91.20%     |
| reporter.mjs | 206       | 199       | 0       | 0            | 7        | 96.60%     |
| review.mjs   | 84        | 58        | 0       | 0            | 26       | 69.05%     |
| trace.mjs    | 414       | 386       | 0       | 1            | 27       | 93.24%     |
| **All**      | **2,242** | **2,060** | **1**   | **2**        | **179**  | **91.88%** |

Unit-only score 2,060 / 2,242 = 91.88%, threshold 85% (Tier 2). Timeouts and load failures are counted as not killed, so this is a conservative lower bound. Stryker's own report alone gives 89.25%, with `review.mjs` at 0% because of the in-process switch limit. No combined unit and acceptance score was needed.

Survivors that matter, killed by the project acceptance tests with the same physical mutant (one targeted row each): removing `proof(record)` from RED replay (`evidence.mjs:154`, killed by AC-54 row 3); removing the CI comparison call (`review.mjs:32`, AC-58); disabling the mixed-kind and mixed-Spec checks (`history.mjs:184` and `:188`, AC-52 rows 2 and 3). Of the other 175 survivors, 68 change only message text. Most of the rest are redundant guards that fail closed elsewhere (`trace.mjs:150`, `:174`, `:177`, `:127`), stricter variants (`history.mjs:201`, `:247`), anchors on regular expressions, or caches (`history.mjs:36`, `:47`). Notable unit gaps for a later maintenance PR: the non-001 implementer `never_writes` list (`history.mjs:154`), consent read from the base only (`history.mjs:259`), and the tip check after history traversal (`history.mjs:100`).

| Check                                                                      | Result                                                                                                                                                                                                                            |
| -------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Unit tests, all 10 `tools/delivery/*.test.mjs` at A                        | 96/96 passed, 3 runs (6.3–6.5 s); 96/96 twice more in the minimal mutation tree                                                                                                                                                   |
| Required regressions, D's eight 000-boot cases on a clean stack, product A | 8/8, run 1 (181 s) and run 2 (110 s)                                                                                                                                                                                              |
| Pending 001 suite on the candidate runner                                  | 57/57 passed in runs 1, 2 and 3 (834, 897, 898 s); discovered = executed by spec, tag, row, project, Playwright ID and location                                                                                                   |
| RED, d2b96f8 suite on cb7f9b1 runner                                       | 57/57 failed (exit 1, 761 s); 57/57 valid RED by independent blob replay                                                                                                                                                          |
| Held-out tests, `tests/verifier/001-delivery-tooling/`                     | 21/21 on A in 3 runs; 0/21 on the pre-feature alias                                                                                                                                                                               |
| Public review on the real repository with real reports and fake CI         | accepted D to a draft verifier tip (exit 0); 14 negatives refused for the stated reason; maintenance PR #53 accepted; real test PR accepted with 57 RED and refused with the wrong product                                        |
| Native CI equivalents at A                                                 | target-determinator: no affected targets; `//tests/acceptance:lint` and `:typecheck` passed; `//:format.check` passed; TruffleHog 3.100.1 found 0 secrets (no network); Compose config valid with health checks and memory limits |
| Lint and format of changed files                                           | eslint and prettier clean on `tools/delivery` and the held-out tests                                                                                                                                                              |
| Executable glue                                                            | 1,345 formatted nonblank lines in the seven modules, plus 132 embedded workflow script lines (anchors once), plus 1 review alias: 1,478 of the authorized 1,500                                                                   |
| Dependencies                                                               | none added; only `scripts.review` changed in `tools/delivery/package.json`; lockfile unchanged                                                                                                                                    |

## Review findings

- History and roles: A touches only `tools/delivery/*.mjs` (17 added files, mode 100644) and `scripts.review`. No acceptance, policy, workflow or lockfile change. Each of the three commits has exactly one Spec, Role, Session, Agent and Model trailer, all `Role: implementer`, one session, not used by the spec author or the test author.
- Anti-cheat: no skip, only, todo or fixme markers, no suppressions, no test detection, no fixture constants in production code. Environment reads are limited to the plan's contract (`BASE`, `HEAD_SHA`, `INPUT`, `GRADE`, `REPO`, `PRODUCT_SHA`, `MERGE_SHA`, `REQUIRED_PRODUCERS`, `GITHUB_*`).
- Assertion parentage: the reporter replays native step events through `merge-reports`; RED requires the first failed `expect` to sit under the first `new:` step, with every earlier step passing. Held-out tests confirm a nested assertion is accepted and a failure in a later step is refused.

## Judgment for the owner

- The CI comparison requires `jobs.json` to list only the required producers, named after them, with steps named `checkout`, the producer and `upload`. A native attempt-jobs response that also lists `target` is refused (real-report check). The current `ci.yml` jobs and steps do not use these names, and no job yet exposes the producer outputs. Activation must align the workflow and the checker before enforcement.
- Production code calls `python3 -I -S` to read zip archives. This is a runtime tool requirement that is not declared anywhere.
- `tools/delivery` has no Bazel target, so ordinary CI does not run its unit tests.
- A missing `REQUIRED_PRODUCERS` in a delivery review is reported as `refused` with a JavaScript error (exit 1), not as a setup error (exit 2).
- Executed-source binding checks the spec file bytes in each trace, not support files. Support files are protected through Git path checks only.
- Test robustness: AC-54's `/\bRED\b/` assertion matched a runner path containing `grade-RED` and passed on the pre-feature base. RED was reproved from a neutral path.

## Not verified

- Final-tip CI at B and the live merge M on GitHub, dispatch identity and the `freshness` job.
- OSV dependency scan, which calls an external service; the lockfile is unchanged from D.
- The macOS CLI smoke test, which needs macOS; the CLI is unchanged from D.
- Activation with real Actions responses.
