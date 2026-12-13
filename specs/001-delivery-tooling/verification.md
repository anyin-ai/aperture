# 001. Delivery tooling — Tier 2 verification

## Outcome

**Local PASS.** Developers can scaffold a spec, check its scenarios, prepare an isolated test-author directory and lock a genuine failing assertion. The grader independently reproduces that proof in a full checkout. Reviewers can check role boundaries and inspect a scorecard and review packet.

Last implementer commit verified: `109d674399363a2b53793fc852fba4cd084b3f88`.

## Evidence per scenario

Run `ap25r.XH0TWd`, project `001-delivery-tooling`, Playwright 1.65.2. Each line gives the required observation and its JUnit case. Times are from `try-33.xml` using the repository launcher. Other runs: workspace install, filtered install with workspace-relative executable wrapper, pnpm symlink and a fresh Compose project. All five runs used one worker, zero retries and zero skips. No flake observed.

- **@AC-1** Then the folder "specs/006-brand-catalog" exists And it contains "spec.md" and "plan.md" with every required heading. **PASS** — `ac-1-a-new-spec-is-scaffolded-with-the-next-number.spec.ts` (4.365s, 5/5).
- **@AC-2** Then the command exits with status 0. **PASS** — `ac-2-a-well-formed-spec-passes-the-check.spec.ts` (0.503s, 5/5).
- **@AC-3** Then the command exits with a non-zero status And the output names the scenario tag and "exactly one When". **PASS** — `ac-3-a-scenario-with-two-whens-is-refused.spec.ts` (0.762s, 5/5).
- **@AC-4** Then the command exits with a non-zero status And the output names the scenario title and the missing tag. **PASS** — `ac-4-a-scenario-without-a-tag-is-refused.spec.ts` (0.369s, 5/5).
- **@AC-5** Then the command exits with a non-zero status And the output names the word and the glossary word to use. **PASS** — `ac-5-a-word-outside-the-glossary-is-refused.spec.ts` (0.373s, 5/5).
- **@AC-6** Then the command exits with a non-zero status And the output names "@AC-2" as having no test. **PASS** — `ac-6-a-scenario-with-no-test-is-reported.spec.ts` (0.31s, 5/5).
- **@AC-7** Then the command exits with a non-zero status And the output names the test file and "@AC-9". **PASS** — `ac-7-a-test-with-no-scenario-is-reported.spec.ts` (0.343s, 5/5).
- **@AC-8** Then the command exits with status 0 And "acceptance.lock" lists each test file with its hash And it records the base commit, the harness hash and the test runner version. **PASS** — `ac-8-tests-that-are-proven-red-are-locked.spec.ts` (0.89s, 5/5).
- **@AC-9** Then the command exits with a non-zero status And the output names the passing test And no "acceptance.lock" is written. **PASS** — `ac-9-a-test-that-already-passes-is-not-locked.spec.ts` (0.824s, 5/5).
- **@AC-10** Then the command exits with a non-zero status And the output names the test and the step that failed. **PASS** — `ac-10-a-test-that-fails-before-reaching-the-specs-own-behavior-is-not-locked.spec.ts` (2.919s, 5/5).
- **@AC-11** Then the command exits with a non-zero status And the output names the changed file. **PASS** — `ac-11-a-changed-locked-test-is-reported.spec.ts` (1.629s, 5/5).
- **@AC-12** Then the command exits with status 0. **PASS** — `ac-12-a-superseding-spec-replaces-an-earlier-test.spec.ts` (1.221s, 5/5).
- **@AC-13** Then a new directory exists that contains "specs/" and "tests/acceptance/" And it contains no "services/", no "apps/" and no git history of them And the output prints the line to start an agent with. **PASS** — `ac-13-a-test-authors-directory-holds-only-what-the-role-may-read.spec.ts` (1.267s, 5/5).
- **@AC-14** Then the command exits with a non-zero status And the output names the commit, the role and the path. **PASS** — `ac-14-a-commit-outside-its-roles-paths-is-refused.spec.ts` (1.196s, 5/5).
- **@AC-15** Then the command exits with a non-zero status And the output names the commit. **PASS** — `ac-15-a-commit-without-a-role-is-refused.spec.ts` (0.991s, 5/5).
- **@AC-16** Then the command exits with a non-zero status And the output names both commits and the shared session. **PASS** — `ac-16-two-roles-in-one-session-are-refused.spec.ts` (0.892s, 5/5).
- **@AC-17** Then the command exits with a non-zero status And the output names the family and both commits. **PASS** — `ac-17-a-tier-2-verifier-on-the-implementers-model-family-is-refused.spec.ts` (0.85s, 5/5).
- **@AC-18** Then "verification.json" has one entry per check And each entry has a status, a metric, a threshold, evidence, a rerun command and a route. **PASS** — `ac-18-the-scorecard-has-one-entry-per-check.spec.ts` (0.83s, 5/5).
- **@AC-19** Then the command exits with a non-zero status And the failing entry is routed to "IMPL". **PASS** — `ac-19-a-metric-below-its-threshold-fails-the-scorecard.spec.ts` (0.674s, 5/5).
- **@AC-20** Then the command exits with status 0 And the entry lists the two surviving mutants for the verifier. **PASS** — `ac-20-few-mutants-are-listed-not-gated.spec.ts` (0.551s, 5/5).
- **@AC-21** Then the output has the eight review-packet sections in the order "AGENTS.md" gives And the section "Not verified" says "none". **PASS** — `ac-21-the-packet-has-the-eight-sections-in-order.spec.ts` (0.663s, 5/5).
- **@AC-22** Then the anti-cheat entry fails And its evidence names the file and the line. **PASS** — `ac-22-a-new-skip-marker-is-flagged.spec.ts` (0.713s, 5/5).
- **@AC-23** Then the command exits with a non-zero status And the output names Docker and how to fix it. **PASS** — `ac-23-doctor-names-what-is-missing.spec.ts` (0.581s, 5/5).
- **@AC-24** Then the command exits with a non-zero status And the output names the test and says the failure is not an assertion. **PASS** — `ac-24-a-harness-error-inside-a-then-is-not-red.spec.ts` (0.936s, 5/5).
- **@AC-25** Then the command exits with status 0 And the output shows the state "approved". **PASS** — `ac-25-a-spec-without-tests-passes-while-it-is-only-approved.spec.ts` (0.378s, 5/5).
- **@AC-26** Then the command exits with a non-zero status And the output says a superseded test is replaced, not edited. **PASS** — `ac-26-an-edited-superseded-test-is-refused.spec.ts` (0.427s, 5/5).
- **@AC-27** Then the entry for the acceptance tests lists "good @AC-1" as retired by "superseder" And the replacement test is listed as run. **PASS** — `ac-27-a-retired-test-stops-running-when-its-replacement-is-delivered.spec.ts` (0.757s, 5/5).
- **@AC-28** Then the command exits with status 0. **PASS** — `ac-28-a-repair-with-an-accepted-dispute-is-allowed.spec.ts` (0.62s, 5/5).
- **@AC-29** Then the command exits with a non-zero status And the output names the changed file and the missing acceptance. **PASS** — `ac-29-a-repair-without-an-accepted-dispute-is-refused.spec.ts` (0.715s, 5/5).
- **@AC-30** Then the command exits with a non-zero status And the output names the last implementer commit as unverified. **PASS** — `ac-30-a-delivery-without-a-verification-of-its-last-commit-is-refused.spec.ts` (1.322s, 5/5).
- **@AC-31** Then the command exits with a non-zero status And the output names the commit and both specs. **PASS** — `ac-31-a-commit-for-another-spec-is-refused.spec.ts` (1.202s, 5/5).
- **@AC-32** Then the command exits with status 0 And the output shows the kind "maintenance". **PASS** — `ac-32-a-maintenance-pull-request-needs-no-spec.spec.ts` (0.93s, 5/5).
- **@AC-33** Then the command exits with a non-zero status And the output names the file and says the change needs a spec pull request. **PASS** — `ac-33-a-maintenance-pull-request-may-not-touch-a-scenario.spec.ts` (0.639s, 5/5).

### Independent boundary checks

- **A test without a lock fails.** On a synthetic test PR for an approved spec, role separation, acceptance integrity and RED proof rejected the missing lock. Adding the proof made the PR valid. The workflow selector found `007-red` even with only the test added and selected it once with both files changed. A README-only diff exited zero with no selections. An approved spec with no tests passed. A valid tested spec appeared in pending only. Delivered specs missing a required lock failed integrity and RED. See `gates.log`, `selector.log`, `roles.log` and `pending.log`.
- **Pre-PR generation works.** The export contained exactly the 156 permitted paths, one new root, no source history, alternates or remote. The CLI passed the Given and reported unknown command `frobnicate` at the new When. A valid comparison in Then failed and locked the test. The original base, four harness hashes, runner and test hash matched independently. After copying back only the test and lock, a full checkout rebuilt the original product and matched that byte-identical lock. Both paths exited 2 with identical output including `Usage: aperture dev`. The separate Bazel grader also accepted the proof. See `isolated.log`, `executions.jsonl`, `real-grader.log` and `evidence-preflight.log`.
- **Bad inputs fail.** Changing only the exported base to forty ones failed before product execution. A wrong existing spec, altered digest, malformed metadata, no pin, missing, non-executable, symlinked and modified binaries, isolated check-only mode and conflicting explicit base were rejected. A full checkout ignored decoy export metadata. Matcher usage errors including `toHaveLength(-1)` failed without a lock; the negative length also failed during the independent full-checkout check. A passing test was refused; a valid failing length comparison was accepted after a test-author commit. See `isolated.log`, `more-matcher.log`, `matcher-ci.log` and `tests/verifier/001-delivery-tooling/lock-boundaries.sh`.
- **Role checks and hooks.** Full and abbreviated commit labels passed. Incidental evidence, stale, malformed, missing, duplicate and fenced-only labels failed. A clean merge passed; merger edits of protected paths failed, including during conflict resolution. All three grading installs suppressed lifecycle and pnpmfile markers; unprotected controls triggered both. The existing scenario-trace held-out check passed. Anti-cheat returned zero hits. Manual review found runner configuration and negative fixture examples, no weakened expectations, product test branches or new suppressions. See `roles.log`, `hooks.log`, `old-held.log` and `grader-anti.log`.
- **Bootstrap RED.** All 33 cases matched the recorded base `b4ab1253fa5c944181b1cbb6ad1a888f075a3975`. Against current main the recorded base differs; ADR 0009 makes this a warning for 001. The new synthetic test PR used the real base with no exemption.

## Try it

As a developer, start at the repository root with `origin/main` fetched, Git, Node 24, pnpm 10.33.4, Bazel 9.3.3 and the repository Rust toolchain. The scoped CLI suite uses fixtures. The role check expects the verifier commit.

```bash
pnpm install --frozen-lockfile --ignore-scripts --ignore-pnpmfile
pnpm lint
./aperture dev spec check 001
./aperture dev spec check --all
./aperture dev role check --base origin/main
./aperture dev verify branch --base origin/main
./aperture dev verify dependencies
ACCEPTANCE_SPEC=001-delivery-tooling pnpm --dir tests/acceptance exec playwright test --retries=0
```

`./aperture dev verify spec 001 --json` and `./aperture dev verify spec 001 --packet` consume local evidence. Populate `reports/unit/`, `reports/acceptance/`, `reports/sarif/` and `reports/mutation/` first. The reports are not committed.

## Unrequested changes

Verifier judgment: `rustfmt.toml` sets edition 2024 repository-wide. `dev verify dependencies` and the matching CI job extend the five named CI checks to enforce the dependency policy. The build, release exclusion, fixture ignore rules, CLI guidance, harness, lock and test changes support the spec or its plan. No other unrelated change identified.

## Changed expectations

No public contract, migration or snapshot change. New thresholds include zero static errors and zero new flaky tests. Tier 2 requires a different verifier model family, a human read and 85% mutation detection from ten changed-line domain/application mutants. The bootstrap acceptance lock and the accepted AC-17 fixture repair are in the delivery. The verifier changed neither tests under `tests/acceptance/` nor locks.

## Not verified

Remote CI, branch protection, code-owner approval and the mandatory human read remain outstanding. The merge base lacks delivery tooling, so the bootstrap workflow uses the PR grader and is non-binding. Local checks did not reproduce Linux Actions, exact TruffleHog/OSV scans or the complete 000 suite, which controls shared project names and ports. The clean stack used existing local images without rebuilding their tags. Dependency checks could not inspect 32 platform-absent packages or Maven licences; dynamic linking of libvips and data-only use of caniuse-lite need review. Maintainer counts and recent activity for every new dependency were not independently established.

## Where to read code

Read the full Tier 2 diff. Start with `.github/workflows/delivery.yml`, `tools/delivery/`, `quality/`, the PR template, `.github/workflows/ci.yml` and `tests/acceptance/_harness/`: these define the grader, rules and runner. Check `specs/001-delivery-tooling/acceptance.lock`, `disputes.md`, tests, fixtures and Playwright projects for changed expectations. Review `apps/cli/` for the development-only boundary. Inspect Cargo manifests and lock, `MODULE.bazel.lock`, `tests/acceptance/package.json` and `pnpm-lock.yaml` for adoption. The six added direct Rust libraries have MIT or Apache-compatible licence choices and local registry release dates between July and November 2026. Cucumber Gherkin 43.1.0 and messages 35.0.0 declare MIT. See `adoption.log`.

## Scorecard and provenance

Fresh GitHub clone on 2026-12-13, macOS arm64, Git 2.56.1, Rust 1.100.1, Node 24.24.0, pnpm 10.33.4 at workspace root. Local run `ap25r.XH0TWd`. Base `bb71d38ab4d81939488a9e56f4afb713946e68fe` and published tip `5272ea4c1db32fd31d5b41e3cbaae7a59d65c2de` are ancestors. Spec and plan match main. No remote run ID.

Spec author: Claude Code / claude-fable-5-2. Bootstrap tests and original implementation: Cursor / claude-opus-5-5-high. AC-17 repair and latest implementation: opencode / openrouter/google/gemini-4-neon. Independent verifier: opencode / openai/gpt-6.3-astra, session `b9834bb6-0497-451d-aa27-fb3b203f317e`.

Before the verifier commit only the stale verdict failed: the grader correctly named `109d67439936` as unverified. Acceptance: 33 of 33 scenarios passed. Unit JUnit: 48 of 48 passed. Static analysis: 0 errors, 4 warnings. Cargo tests passed (140 default and 12 development); Clippy, TypeScript, root ESLint, Bazel tests and format, release command exclusion, Compose checks, stand-in smoke and local Gitleaks passed. The isolated project had four healthy services, HTTP health and web root responded and its resources were removed. The separate Prettier check flagged 22 files on input versus 20 on main, adding the delivery workflow and inherited verification document.

Cargo-mutants exercised all 42 mutants on changed delivery-library lines in the final repair: 29 caught, eight unviable, five survived. Survivors: `check.rs:89` remove negation; `check.rs:93` swap OR for AND or inequality for equality; `scenarios.rs:141` default the parse result; `verify.rs:374` remove negation. No changed domain/application lines; mutation percentage skipped. The raw report was converted to mutation-testing JSON without reclassifying survivors. See `mut2/mutants.out/outcomes.json`.
