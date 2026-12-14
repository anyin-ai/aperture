# 001. Delivery tooling: disputes

## `tests/acceptance/001-delivery-tooling/ac-17-a-tier-2-verifier-on-the-implementers-model-family-is-refused.spec.ts`

The test asserted `model_families: {}` in `quality/roles.yaml` and replaced only that empty literal, which broke once `quality/roles.yaml` carried populated `model_families` entries. The `@AC-17` scenario only requires a Tier 2 fixture spec whose implementer and verifier commits name models of one family. On 2026-12-09 the maintainer approved repairing `AC-17` to replace the entire `model_families:` section whether empty or populated.

Status: accepted

## `tests/acceptance/_harness/suite.ts`

`tests/acceptance/_harness/suite.ts` passed raw `lock.retires[].file` paths directly into Playwright's `testIgnore` on the `required` project without validating retirement declarations or escaping glob characters. That allowed unvalidated retirements to hide tests, hid active co-located `@AC-*` tests sharing a file with a retired scenario, excluded glob-matched sibling files (such as `old*.spec.ts` hiding `oldX.spec.ts`), and left `pending` unaligned with `required`.

The maintainer authorized a one-time scoped repair of `tests/acceptance/_harness/suite.ts` (validating each retirement against `Supersedes`, target spec/scenario/lock, non-self/acyclic active replacement, and exact AST `(describe, test)` case identity via `grepInvert` in both `required` and `pending` while keeping explicit `ACCEPTANCE_SPEC` RED runs untouched) and updating only the matching `tests/acceptance/_harness/suite.ts` harness hash in `specs/001-delivery-tooling/acceptance.lock`.

Status: accepted

## `tests/acceptance/001-delivery-tooling/ac-5-a-word-outside-the-glossary-is-refused.spec.ts`

Test: `tests/acceptance/001-delivery-tooling/ac-5-a-word-outside-the-glossary-is-refused.spec.ts`

The `@AC-5` scenario in `specs/001-delivery-tooling/spec.md` states `Given the fixture spec "banned-word", which says "tenant" for a workspace`, and `docs/glossary.md` defines `Workspace` as the unit of data and permissions (and the product word for database `tenant`) while defining `Organization` as the account that owns one or more workspaces. Both the locked `ac-5` test and the glossary checker recommended only `"Organization"` even when `"tenant"` is used for a workspace.

The maintainer accepted this dispute and authorized a narrow bootstrap repair limited strictly to `tests/acceptance/001-delivery-tooling/ac-5-a-word-outside-the-glossary-is-refused.spec.ts` and its matching entry hash in `specs/001-delivery-tooling/acceptance.lock` (preserving the shared `004-banned-word` fixture, all other locks, exit status 1, and offending `"tenant"` checks, while requiring the `"Workspace"` recommendation linked to its glossary meaning and rejecting Organization-only guidance), followed by updating the `"tenant"` diagnostic in `tools/delivery/src/check.rs`.

Status: accepted

## `tests/acceptance/_harness/suite.ts` and `tests/acceptance/_harness/cli.ts` (2026-12-14)

Review findings identified three harness issues in `tests/acceptance/_harness/suite.ts` (heading and Gherkin fence grammar diverging from CommonMark/Rust `markdown.rs`, missing runtime shape validation in `loadLock()` allowing non-array `retires`/`tests` to throw during Playwright config loading, and terminal retirement chain selection) and a working-directory issue in `tests/acceptance/_harness/cli.ts` (product CLI `cwd` during staged proofs).

On 2026-12-14 the maintainer explicitly approved a one-time scoped bootstrap repair limited strictly to `tests/acceptance/_harness/suite.ts` (CommonMark H2/Supersedes/Gherkin fence grammar, `loadLock()` shape validation, and unique terminal retirement chain selection) and `tests/acceptance/_harness/cli.ts` (product `cwd`), refreshing only those two matching harness hashes in `specs/001-delivery-tooling/acceptance.lock` with all 33 acceptance test files unchanged.

Status: accepted

## `tests/acceptance/001-delivery-tooling/checkout.ts` (2026-12-14)

`checkout()` created temporary fixture directories under `tmpdir()` (`aperture-001-*`) without removing them after Playwright tests or on setup errors, leaking temp directories across runs.

On 2026-12-14 the maintainer explicitly accepted a separate scoped fixture cleanup repair limited strictly to `tests/acceptance/001-delivery-tooling/checkout.ts` (registering cleanup after the test and on worker exit for cached imports, only inside Playwright workers detected via `TEST_WORKER_INDEX` to remove only the exact temp directories created by `checkout()`, cleaning up on setup errors without suppressing errors, and keeping standalone Node imports free of global hooks) and updating only its matching support hash in `specs/001-delivery-tooling/acceptance.lock`, with no behavior changes to fixtures, assertions, tests, or reports.

Status: accepted

## `tests/acceptance/001-delivery-tooling/ac-18-the-scorecard-has-one-entry-per-check.spec.ts`

On 2026-12-14 the maintainer explicitly approved a scoped repair of `tests/acceptance/001-delivery-tooling/ac-18-the-scorecard-has-one-entry-per-check.spec.ts` strengthening the `entry.metric` and `entry.threshold` assertions from `.not.toBe("")` to `.toMatch(/\S/)` (matching `entry.rerun`) and updating only this matching test hash in `specs/001-delivery-tooling/acceptance.lock`.

Status: accepted
