# Verification of Spec 001

Last implementer commit verified: `d9a6461947d1d63bc9b2bf4ec53dce09fc0339ea`

## Outcome

**FAIL.** Developers can scaffold, validate and lock the supplied examples, prepare role directories and render scorecards and review packets. All 33 locked examples passed four runs each. The RED proof correctly distinguished the planned command’s output from unrelated fixture assertions in all held-out cases. Three dependency policy errors still block a passing scorecard. They route to IMPL.

### Held-out RED proof checks (AC-8 and AC-10)

For each observation I created a new local copy of `007-red`. Its plan adds only `aperture dev frobnicate`. Given returned a fixture with status and output both set to `pending`. When called the planned command against a stand-in launcher that printed `unknown command` on stderr and exited 2. The test stored the result in `const output = await when(...)` unless the table specifies direct destructuring. Then asserted `expect(value).toBe("ready")` with the same step text in the spec and test. I committed the fixture locally before running `aperture dev spec lock red`.

| Then text | Value | Exit and lock | Judgment |
|---|---|---|---|
| the fixture status is ready | `fixture.status` | 1, no lock | Correct |
| the status of the fixture is ready | `fixture.status` | 1, no lock | Correct |
| the output of the fixture is ready | `fixture.output` | 1, no lock | Correct |
| the fixture status is ready for aperture dev frobnicate | `fixture.status` | 1, no lock | Fixed |
| a message says ready | `output.stdout` | 0, RED lock written | Correct |
| a message says ready | `fixture.status` | 1, no lock | Correct |
| a message says ready | `output.status` after shadowing output with fixture | 1, no lock | Correct |
| a message says ready | `output["stdout"]` | 0, RED lock written | Fixed |
| a message says ready | `stdout` from `const {stdout}=await when(...)` | 0, RED lock written | Correct |
| a message says ready | `stdout` from a later `const {stdout}=output` | 0, RED lock written | Fixed |
| the output says ready | `output.stdout.trim()` | 0, RED lock written | Fixed |

The indirect form now locks with the destructuring either immediately after When or inside Then. I repeated the comparison with the step “the command exits with status 0” and `expect(value).toBe(0)`. Direct `output.status`, direct destructuring, a later `const {status}=output`, and `const saved=output` with an assertion on `saved.status` all locked. The same assertion on the Given fixture’s status was rejected.

A chain of two constants leading to `output.stdout` also locked. Aliasing a fixture, destructuring its status, or shadowing the output name with the fixture before assigning an alias all produced `FAILS TOO EARLY` and left no lock. These are checks on specific expressions. General JavaScript data flow and arbitrary application behavior remain outside this evidence. No held-out tests are committed with a failing verdict.

### Dependency policy failure (IMPL)

`aperture dev verify dependencies` exited 1 with three errors and zero warnings. The versions are already in the merge base. The new check makes the existing entries visible.

- `@img/sharp-wasm32@0.35.6` lacks the required dynamic-linking evidence.
- `caniuse-lite@1.0.30001829` lacks the required data-only evidence.
- `org.checkerframework:dataflow-nullaway:4.3.1` declares `GPL-2.0-only WITH Classpath-exception-2.0`, absent from the allow-list.

## Evidence per scenario

The table gives the verdict on each named example. The local Playwright JUnit report recorded 33 tests, zero failures, zero errors and zero skips in 23.70 seconds. Each row corresponds to one matching test title under `tests/acceptance/001-delivery-tooling/`. Three additional runs produced `99 passed` with retries disabled.

| Example | Verdict | Expected observation and test evidence |
|---|---|---|
| AC-1 | PASS | After 005, both template files existed in `006-brand-catalog` with all required headings. |
| AC-2 | PASS | Checking `good` exited 0. |
| AC-3 | PASS | Nonzero exit named AC-1 and “exactly one When”. |
| AC-4 | PASS | Nonzero exit named “Greeting without a tag” and the missing AC-n tag. |
| AC-5 | PASS | Exit 1 named “tenant” and recommended Workspace for the unit of data and permissions. |
| AC-6 | PASS | Nonzero exit identified AC-2 as having no acceptance test. |
| AC-7 | PASS | Nonzero exit identified AC-9 and `ac-9-greeting-in-french.spec.ts`. |
| AC-8 | PASS | Exit 0 wrote the test paths, matching SHA-256, main SHA, steps hash and Playwright version. |
| AC-9 | PASS | Refusal named the passing frobnicate test and left no lock. |
| AC-10 | PASS | The `setup-error` example exited nonzero naming the frobnicate test and “Given a checkout”. Held-out fixture observations were also refused. |
| AC-11 | PASS | Refusal named the changed locked greeting file. |
| AC-12 | PASS | The declared replacement and retirement in `superseder` exited 0. |
| AC-13 | PASS | Export had specs and acceptance tests, excluded apps and services from files and history, and printed the agent prompt. |
| AC-14 | PASS | Refusal named the commit, implementer and protected greeting test. |
| AC-15 | PASS | Refusal identified the commit with “no Role trailer”. |
| AC-16 | PASS | Refusal named both commit prefixes and `shared-session`. |
| AC-17 | PASS | Tier 2 refusal named both commit prefixes and `fixture-family`. |
| AC-18 | PASS | The generated JSON contained all ten checks in order with status, metric, threshold, evidence, rerun and route. |
| AC-19 | PASS | The below-threshold run exited nonzero with mutation as the sole failure, routed to IMPL. |
| AC-20 | PASS | Exit 0 listed both surviving mutants in `greeting.rs` on lines 4 and 6. |
| AC-21 | PASS | The eight headings matched AGENTS.md in order and Not verified contained “none”. |
| AC-22 | PASS | A new skip failed anti-cheat with the exact path and line. |
| AC-23 | PASS | With an unavailable Docker socket, doctor exited nonzero and advised starting Docker. |
| AC-24 | PASS | The harness throw was refused with the test name and “which is not an assertion”. |
| AC-25 | PASS | The approved-only fixture exited 0 with state “approved”. |
| AC-26 | PASS | Refusal said “a superseded test is replaced, not edited”. |
| AC-27 | PASS | The report retired good AC-1 by superseder and marked the replacement greeting-and-date test as run. |
| AC-28 | PASS | A changed hash with an accepted dispute exited 0. |
| AC-29 | PASS | Refusal named the changed file and said the dispute “is not marked accepted”. |
| AC-30 | PASS | Refusal identified the latest implementer SHA as unverified. |
| AC-31 | PASS | Refusal named the offending commit and both “001” and “other”. |
| AC-32 | PASS | README-only maintainer branch exited 0 with kind “maintenance”. |
| AC-33 | PASS | Refusal named `specs/001-good/spec.md` and required a spec pull request. |

Additional held-out checks rejected a missing persona, two personas, duplicate AC identifiers and zero When steps. Tier 2 fixture reports passed at 0/9, 9/10 and 17/20 mutants detected and failed at 8/10 and 16/20. Both existing verifier scripts passed.

Six concurrent test-author exports to distinct directories all succeeded. Of six concurrent exports to the same directory, one succeeded and five reported that the directory already existed. All seven exports retained their metadata and original spec and excluded apps and services. A clean fixture passed branch verification. An unstaged edit and the same staged edit both exited 1 naming the changed spec.

## Try it

Run from the repository root with the locked Rust and JavaScript dependencies installed.

```sh
cargo build --locked -p aperture-cli --features development
export ACCEPTANCE_APERTURE="$PWD/target/debug/aperture"
"$ACCEPTANCE_APERTURE" dev spec check 001
pnpm --dir tests/acceptance exec playwright test --project=required 001-delivery-tooling
pnpm --dir tests/acceptance exec playwright test --project=required 001-delivery-tooling --repeat-each=3 --workers=2 --reporter=list
"$ACCEPTANCE_APERTURE" dev verify dependencies
"$ACCEPTANCE_APERTURE" dev verify spec 001 --json
"$ACCEPTANCE_APERTURE" dev verify spec 001 --packet
```

The scorecard also consumes unit JUnit under `reports/unit` and SARIF under `reports/sarif`.

## Unrequested changes

Verifier judgment. The standalone `verify dependencies` command, sixth delivery CI check and versioned licence evidence extend the five named CI checks. The plan includes the dependency policy and the repository requires enforcement. Root `rustfmt.toml` also sets the edition globally. I found no service or contract changes.

## Changed expectations

The new policy files define review rules and licence checks, 70% and 85% mutation thresholds from ten mutants, and zero new flakes. The acceptance harness separates required from pending tests. Spec 001 adds a lock and records accepted bootstrap repairs in `disputes.md`. Spec and plan match the merge base. No public API, database migration or snapshot changed.

## Not verified

- No live stack or Spec 000 suite. Spec 001 runs local fixture repositories with no service changes. Docker unavailability was simulated with a nonexistent socket.
- No repository-wide CI, remote workflow verdicts, branch protection, secret or vulnerability scans, or human approval. PR 25 explicitly uses an advisory PR-built grader because the merge base lacks this tooling.
- No real mutation run. The scorecard found no changed domain or application files in scope and cargo-mutants was unavailable. The synthetic checks above exercise report handling only.
- No independent upstream maintenance and ownership audit for every new dependency. Build evidence and the policy findings above cover local compatibility and declared licences. The plan does not list the merger and tracer candidates requested by ADR 0009.
- I reviewed the diff by scope and read the changed checks and tests selectively. The required full human code read remains outstanding.

## Where to read code

Read `tools/delivery/src/red.rs` and `red-reporter.mjs` for the observation checks and `dependencies.rs`, `tools/delivery/licence-evidence.json` and `quality/dependencies.yaml` for the three findings. Review `.github/workflows/delivery.yml` for the bootstrap exception, the other `quality/` files for thresholds and scan rules, and the harness, locks, role and verification code for which tests and commits count. Check Cargo, Bazel and pnpm changes for new dependencies. ADR 0009 requires a human to read the entire bootstrap change.

## Scorecard and provenance

- Clean remote clone with the unpublished implementation fetched locally and checked out detached on 2026-12-14, macOS arm64, rustc 1.100.1, Node 26.15.0, pnpm 10.33.4, Playwright 1.65.2 and Bazel 9.3.3. Merge base `5dcdc6aa2747a91c90dcb0ee3d2948fd2a1c601f` was an ancestor of the verified commit. Local runs have no GitHub run ID.
- `cargo test --locked --offline -p aperture-cli -p aperture-delivery --features development` passed 215 tests. Bazel with `--config=ci --config=lint` passed all five test targets under `//apps/cli/...`, `//tools/delivery/...` and `//tests/acceptance/...`. Cargo fmt, Clippy, TypeScript, acceptance Prettier and ESLint passed.
- The verifier used the five Bazel JUnit files, Playwright JUnit and ESLint SARIF 2.1.0 produced with the temporary Microsoft ESLint formatter 3.1.0. `dev verify spec 001 --json` exited 1. Structure, trace, integrity, anti-cheat (zero hits and no new suppressions found), acceptance and unit passed. RED was waived by ADR 0009 and mutation was out of scope. Static analysis reported the three policy errors. Role separation on the incoming commit reported the previous stale verdict naming `3ba9374`, which this report supersedes.
- Spec supplied on main. Bootstrap tests and implementation share the implementer role under ADR 0009. Implementation trailers identify Cursor with Claude Opus 5.5 and OpenCode with Gemini 4 Neon. This independent verifier used Codex with GPT-6, session `01a27547-e668-7ec3-8032-651f1cb0c8d6`.
