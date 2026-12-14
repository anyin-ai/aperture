# 001. Delivery tooling: disputes

## `tests/acceptance/001-delivery-tooling/ac-17-a-tier-2-verifier-on-the-implementers-model-family-is-refused.spec.ts`

The test asserted `model_families: {}` in `quality/roles.yaml` and replaced only that empty literal, which broke once `quality/roles.yaml` carried populated `model_families` entries. The `@AC-17` scenario only requires a Tier 2 fixture spec whose implementer and verifier commits name models of one family. On 2026-12-09 the maintainer approved repairing `AC-17` to replace the entire `model_families:` section whether empty or populated.

Status: accepted

## `tests/acceptance/_harness/suite.ts`

`tests/acceptance/_harness/suite.ts` passed raw `lock.retires[].file` paths directly into Playwright's `testIgnore` on the `required` project without validating retirement declarations or escaping glob characters. That allowed unvalidated retirements to hide tests, hid active co-located `@AC-*` tests sharing a file with a retired scenario, excluded glob-matched sibling files (such as `old*.spec.ts` hiding `oldX.spec.ts`), and left `pending` unaligned with `required`.

The maintainer authorized a one-time scoped repair of `tests/acceptance/_harness/suite.ts` (validating each retirement against `Supersedes`, target spec/scenario/lock, non-self/acyclic active replacement, and exact AST `(describe, test)` case identity via `grepInvert` in both `required` and `pending` while keeping explicit `ACCEPTANCE_SPEC` RED runs untouched) and updating only the matching `tests/acceptance/_harness/suite.ts` harness hash in `specs/001-delivery-tooling/acceptance.lock`.

Status: accepted
