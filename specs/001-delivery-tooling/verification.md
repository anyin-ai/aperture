# 001. Delivery tooling — Tier 2 verification

## Outcome

**PASS — all 33 developer scenarios.** Developers can scaffold and check a spec, isolate a test author, lock a failing assertion, detect changes to locked tests, check role boundaries and diagnose missing tools. Reviewers can inspect a scorecard and an eight-section packet. The bootstrap still requires a human to read the full diff.

Last implementer commit verified: `3ba9374f10d39ea889aef7953b9ec82e2ff3a1b0`.

## Evidence per scenario

Each entry gives the approved Then and its continuations, followed by the matching Playwright result. The file is relative to `tests/acceptance/001-delivery-tooling/`. Times are from `001-1.xml` (Mac launcher) and `junit.xml` (guest); line numbers refer to the guest’s `required.log`. The same file and case title passed twice more on macOS with the copied CLI (`001-2.xml`, `001-3.xml`). One worker, zero retries, skips or observed flakes.

- **@AC-1** Then the folder "specs/006-brand-catalog" exists And it contains "spec.md" and "plan.md" with every required heading. **PASS** — `ac-1-a-new-spec-is-scaffolded-with-the-next-number.spec.ts` (0.831s / 0.175s; line 40).
- **@AC-2** Then the command exits with status 0. **PASS** — `ac-2-a-well-formed-spec-passes-the-check.spec.ts` (0.315s / 0.248s; line 51).
- **@AC-3** Then the command exits with a non-zero status And the output names the scenario tag and "exactly one When". **PASS** — `ac-3-a-scenario-with-two-whens-is-refused.spec.ts` (0.216s / 0.187s; line 62).
- **@AC-4** Then the command exits with a non-zero status And the output names the scenario title and the missing tag. **PASS** — `ac-4-a-scenario-without-a-tag-is-refused.spec.ts` (0.214s / 0.158s; line 67).
- **@AC-5** Then the command exits with a non-zero status And the output names the word and the glossary word to use. **PASS** — `ac-5-a-word-outside-the-glossary-is-refused.spec.ts` (0.226s / 0.177s; line 68).
- **@AC-6** Then the command exits with a non-zero status And the output names "@AC-2" as having no test. **PASS** — `ac-6-a-scenario-with-no-test-is-reported.spec.ts` (0.332s / 0.267s; line 69).
- **@AC-7** Then the command exits with a non-zero status And the output names the test file and "@AC-9". **PASS** — `ac-7-a-test-with-no-scenario-is-reported.spec.ts` (0.37s / 0.264s; line 70).
- **@AC-8** Then the command exits with status 0 And "acceptance.lock" lists each test file with its hash And it records the base commit, the harness hash and the test runner version. **PASS** — `ac-8-tests-that-are-proven-red-are-locked.spec.ts` (1.099s / 0.944s; line 71).
- **@AC-9** Then the command exits with a non-zero status And the output names the passing test And no "acceptance.lock" is written. **PASS** — `ac-9-a-test-that-already-passes-is-not-locked.spec.ts` (1.044s / 0.897s; line 72).
- **@AC-10** Then the command exits with a non-zero status And the output names the test and the step that failed. **PASS** — `ac-10-a-test-that-fails-before-reaching-the-specs-own-behavior-is-not-locked.spec.ts` (1.085s / 1.039s; line 41).
- **@AC-11** Then the command exits with a non-zero status And the output names the changed file. **PASS** — `ac-11-a-changed-locked-test-is-reported.spec.ts` (0.325s / 0.281s; line 42).
- **@AC-12** Then the command exits with status 0. **PASS** — `ac-12-a-superseding-spec-replaces-an-earlier-test.spec.ts` (0.567s / 0.387s; line 43).
- **@AC-13** Then a new directory exists that contains "specs/" and "tests/acceptance/" And it contains no "services/", no "apps/" and no git history of them And the output prints the line to start an agent with. **PASS** — `ac-13-a-test-authors-directory-holds-only-what-the-role-may-read.spec.ts` (0.297s / 0.224s; line 44).
- **@AC-14** Then the command exits with a non-zero status And the output names the commit, the role and the path. **PASS** — `ac-14-a-commit-outside-its-roles-paths-is-refused.spec.ts` (0.319s / 0.222s; line 45).
- **@AC-15** Then the command exits with a non-zero status And the output names the commit. **PASS** — `ac-15-a-commit-without-a-role-is-refused.spec.ts` (0.273s / 0.205s; line 46).
- **@AC-16** Then the command exits with a non-zero status And the output names both commits and the shared session. **PASS** — `ac-16-two-roles-in-one-session-are-refused.spec.ts` (0.361s / 0.178s; line 47).
- **@AC-17** Then the command exits with a non-zero status And the output names the family and both commits. **PASS** — `ac-17-a-tier-2-verifier-on-the-implementers-model-family-is-refused.spec.ts` (0.376s / 0.196s; line 48).
- **@AC-18** Then "verification.json" has one entry per check And each entry has a status, a metric, a threshold, evidence, a rerun command and a route. **PASS** — `ac-18-the-scorecard-has-one-entry-per-check.spec.ts` (0.566s / 0.386s; line 49).
- **@AC-19** Then the command exits with a non-zero status And the failing entry is routed to "IMPL". **PASS** — `ac-19-a-metric-below-its-threshold-fails-the-scorecard.spec.ts` (0.338s / 0.242s; line 50).
- **@AC-20** Then the command exits with status 0 And the entry lists the two surviving mutants for the verifier. **PASS** — `ac-20-few-mutants-are-listed-not-gated.spec.ts` (0.343s / 0.214s; line 52).
- **@AC-21** Then the output has the eight review-packet sections in the order "AGENTS.md" gives And the section "Not verified" says "none". **PASS** — `ac-21-the-packet-has-the-eight-sections-in-order.spec.ts` (0.602s / 0.383s; line 53).
- **@AC-22** Then the anti-cheat entry fails And its evidence names the file and the line. **PASS** — `ac-22-a-new-skip-marker-is-flagged.spec.ts` (0.633s / 0.458s; line 54).
- **@AC-23** Then the command exits with a non-zero status And the output names Docker and how to fix it. **PASS** — `ac-23-doctor-names-what-is-missing.spec.ts` (0.828s / 0.485s; line 55).
- **@AC-24** Then the command exits with a non-zero status And the output names the test and says the failure is not an assertion. **PASS** — `ac-24-a-harness-error-inside-a-then-is-not-red.spec.ts` (1.017s / 1.095s; line 56).
- **@AC-25** Then the command exits with status 0 And the output shows the state "approved". **PASS** — `ac-25-a-spec-without-tests-passes-while-it-is-only-approved.spec.ts` (0.212s / 0.211s; line 57).
- **@AC-26** Then the command exits with a non-zero status And the output says a superseded test is replaced, not edited. **PASS** — `ac-26-an-edited-superseded-test-is-refused.spec.ts` (0.552s / 0.398s; line 58).
- **@AC-27** Then the entry for the acceptance tests lists "good @AC-1" as retired by "superseder" And the replacement test is listed as run. **PASS** — `ac-27-a-retired-test-stops-running-when-its-replacement-is-delivered.spec.ts` (0.651s / 0.409s; line 59).
- **@AC-28** Then the command exits with status 0. **PASS** — `ac-28-a-repair-with-an-accepted-dispute-is-allowed.spec.ts` (0.319s / 0.259s; line 60).
- **@AC-29** Then the command exits with a non-zero status And the output names the changed file and the missing acceptance. **PASS** — `ac-29-a-repair-without-an-accepted-dispute-is-refused.spec.ts` (0.327s / 0.257s; line 61).
- **@AC-30** Then the command exits with a non-zero status And the output names the last implementer commit as unverified. **PASS** — `ac-30-a-delivery-without-a-verification-of-its-last-commit-is-refused.spec.ts` (0.411s / 0.183s; line 63).
- **@AC-31** Then the command exits with a non-zero status And the output names the commit and both specs. **PASS** — `ac-31-a-commit-for-another-spec-is-refused.spec.ts` (0.4s / 0.181s; line 64).
- **@AC-32** Then the command exits with status 0 And the output shows the kind "maintenance". **PASS** — `ac-32-a-maintenance-pull-request-needs-no-spec.spec.ts` (0.304s / 0.158s; line 65).
- **@AC-33** Then the command exits with a non-zero status And the output names the file and says the change needs a spec pull request. **PASS** — `ac-33-a-maintenance-pull-request-may-not-touch-a-scenario.spec.ts` (0.264s / 0.148s; line 66).

### Independent checks

- **Glossary:** on `e86c68a6` the repaired AC-5 failed at line 30: the diagnostic recommended only Organization (`old-fail.log`). On the verified implementation the same test exited successfully. The command itself returned 1 for “tenant” and distinguished Workspace (unit of data and permissions) from Organization (account owning workspaces). Both explicit meanings and uppercase input received that distinction. An unrelated “LLM call” got only Probe; a quoted literal, a substring and a neutral Workspace sentence passed (`ac5-probe.log`). This checks the merged scenario, not a future disambiguation policy.
- **Runner:** the workspace symlink and standalone hoisted Playwright 1.65.2 layouts both locked a synthetic assertion failure (`layouts.log`). The held-out lock and scenario-trace boundary scripts passed. Independent hashing matched 33 tests, 63 support files and four harness files; trace and integrity had no findings. Manual diff inspection and the branch scan found no unexplained suppression, weaker assertion, test-detection branch or skip.
- **Boot:** the isolated guest started with no containers, custom networks or volumes and a free port 8080. Only pinned PostgreSQL and Traefik images were staged. The unfiltered required project passed all eight boot cases (startup, web, edge, status, logs, shutdown, port conflict, database outage) and all 33 delivery cases. Test and teardown exits were 0; HEAD and tree stayed clean. The supplied host inventories matched before and after. All 81 manifest entries, the full-history bundle, case identities, console output and JUnit were checked independently.

## Try it

As the developer, run from the repository root with Git, Node 24, pnpm 10.33.4, Bazel 9.3.3 and the pinned Rust toolchain. This scoped run uses fixtures.

```bash
pnpm --config.ignore-pnpmfile=true --config.manage-package-manager-versions=false install --frozen-lockfile --ignore-scripts --ignore-pnpmfile
./aperture dev spec check 001
./aperture dev spec check --all --only scenario-trace
./aperture dev spec check --all --only acceptance-integrity
./aperture dev verify dependencies
pnpm --dir tests/acceptance exec playwright test --project=required 001-delivery-tooling/
```

## Unrequested changes

Verifier judgment: `rustfmt.toml` selects the 2024 edition repository-wide. `dev verify dependencies` and its CI job enforce the planned dependency policy beyond the five named CI checks. The remaining changes support the scenarios, plan, accepted repairs or verification.

## Changed expectations

No public contract, migration, snapshot, glossary or approved scenario changed. New policy requires zero static errors and zero new flaky tests. Tier 2 requires an independent model family, a human read and 85% detection from ten changed-line domain/application mutants. The bootstrap adds the lock and records accepted repairs to the AC-17 family fixture, exact retirement selection in the harness, and AC-5. The AC-5 repair commit changed only its test and matching SHA-256; the shared fixture is identical. The diagnostic now explains both meanings.

## Not verified

Hosted Actions, branch protection, code-owner approval and the mandatory full human read remain outstanding. The isolated run used Ubuntu 24.04 ARM64 on OrbStack, not hosted x64. The macOS Docker stand-in verified both Linux image loads and Compose invocation on free port **58618**, with an unreachable daemon socket. Default-port macOS confirmation awaits hosted CI. Local Bazel ran all targets rather than hosted affected-target selection. TruffleHog ran without live secret verification.

The merge base builds a CLI but has no delivery grader. The bootstrap uses the candidate grader as advisory evidence. ADR 0009 waives RED proof for 001; it was **skipped**, not proved. The mutation percentage also skips: no changed lines match `**/domain/**` or `**/application/**`. Dependency checks could not inspect 65 platform-absent package licences or missing Maven licence metadata.

## Where to read code

- Read `.github/workflows/delivery.yml`, `.github/workflows/ci.yml`, `.github/pull_request_template.md`, `tools/delivery/`, `quality/` and `tests/acceptance/_harness/` first: these control the grader, CI, policy, evidence and retirement selection.
- Compare `specs/001-delivery-tooling/acceptance.lock` with `disputes.md`, the tests, fixtures and Playwright projects. Check AC-5 against `tools/delivery/src/check.rs` and the glossary. The auth path pattern also matches AC-13’s “author” filename; inspect the exported directory and Git history boundary.
- Check `apps/cli/` for the development-only boundary. Review `Cargo.toml`, crate manifests, `Cargo.lock`, `MODULE.bazel.lock`, `tests/acceptance/package.json` and `pnpm-lock.yaml` for adoption and version changes. Registry and repository evidence in `adoption.log` covers seven Rust libraries (glob, pulldown-cmark, quick-xml, regex, sha2, spdx, yaml-rust2) and Cucumber Gherkin and messages. All nine have a recent release, recent activity, multiple maintainers or organization backing, compatible MIT or Apache-2.0 terms and working builds.

## Scorecard and provenance

2026-12-14. Base `5dcdc6aa2747a91c90dcb0ee3d2948fd2a1c601f` is merged. Verified tree `a2f3eced479242bec9a495236c201d969ba85e36`. Published PR tip `d2eb6ec5ba6ea04384c265e04058dc8fa5513a08` is not the tested revision. The candidate retains its first parent and excludes that merge and the separate comments-policy commit `94b66ca5`.

- `pr25-verifier-3ba9.z4RH78`, macOS ARM64, clean full clone. Candidate `score.log`: seven passes, two skips and one expected failure because the previous verdict named an older implementation. All 35 inputs matched `digests.txt`. 33/33 acceptance, 48/48 unit JUnit, zero static errors and two licence warnings. Bazel 16/16 targets, 174 Cargo test executions, format, optimized CLI command exclusion, Compose validation, OSV, Gitleaks and offline TruffleHog passed.
- Independent changed-line sample outside the gate: cargo-mutants 27.1.0, 44 mutations, 39 caught (including both glossary-guidance replacements), three timeouts at `markdown.rs:236,245`, one unviable at `role.rs:310`, one survivor at `markdown.rs:233` (OR to AND in word-boundary detection). See `mutation-adapter.log` and `mut-results/mutants.out/outcomes.json`. No percentage claimed.
- `pr25-boot.qrp8FmWh`, Ubuntu ARM64, Node 24.22.1, pnpm 10.33.4, Playwright 1.65.2, Docker 29.1.3, Compose 2.40.3. Guest run 14:08:57–14:11:05 UTC; JUnit SHA-256 `788efca135ad56556be6b38bf51fd266bd86d8f8537db88d8cedda81fab2c717`. No hosted run ID.
- Spec baseline: maintainer with Claude Fable 5.2 (Claude Code co-author). Bootstrap tests and original implementation: Cursor / `claude-opus-5-5-high` under the implementer role. Repairs and latest implementation: opencode / `openrouter/google/gemini-4-neon`. Independent verifier: opencode / `openai/gpt-6.3-astra`, session `ses_d8bb5323cffejAlCMJ9DL6csn0`.
