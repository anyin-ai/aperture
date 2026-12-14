# 001. Delivery tooling: disputes

## Retirement selection in the shared acceptance harness hid active co-located tests and glob siblings

Test: `tests/acceptance/_harness/suite.ts`

`tests/acceptance/_harness/suite.ts` passed raw `lock.retires[].file` paths directly into Playwright's `testIgnore` on the `required` project without validating retirement declarations or escaping glob characters. That allowed unvalidated retirements to hide tests, hid active co-located `@AC-*` tests sharing a file with a retired scenario, excluded glob-matched sibling files (such as `old*.spec.ts` hiding `oldX.spec.ts`), and left `pending` unaligned with `required`.

The maintainer authorized a one-time scoped repair of `tests/acceptance/_harness/suite.ts` (validating each retirement against `Supersedes`, target spec/scenario/lock, and active replacement, excluding only exact validated `(file, @AC-n)` cases via `grepInvert` in both `required` and `pending` while keeping explicit `ACCEPTANCE_SPEC` RED runs untouched) and updating only the matching `tests/acceptance/_harness/suite.ts` harness hash in `specs/001-delivery-tooling/acceptance.lock`.

Status: accepted
