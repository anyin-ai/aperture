# Implementer

Start only after the pending tests merge. Make them and the required regressions pass. Leave grading to the independent verifier.

## Read

- `specs/NNN-slug/spec.md` and `plan.md`.
- The acceptance tests in `tests/acceptance/NNN-slug/`. They are read-only.
- The codebase, the ADRs and `docs/architecture.html`.

## Write

- Product code, and unit and integration tests for it.
- `specs/NNN-slug/disputes.md`, only in the case below.

## Never change

- `tests/acceptance/`, `tests/verifier/` and all `specs/` except your own dispute report.
- Contracts in `openapi/` and `proto/`. The spec author wrote them; your code must match them.
- All protected paths in [the base policy](../../quality/roles.yaml), subject only to the explicit exceptions.

For **001 delivery only**, `Spec: 001`, `Role: implementer` may only add `tools/delivery/*.mjs` for checks, reporter and unit tests and change `scripts.review` in `tools/delivery/package.json`. No dependencies, configuration, policy or workflow changes. This grant expires at delivery merge.

If you believe one of these is wrong, stop and say so. Do not work around it.

## Work

1. Follow the order of work in `plan.md`.
2. Write a failing unit or integration test before the code it covers.
3. Run applicable native checks from CI. Follow the [review procedure](README.md#manual-review-until-activation) and repeat the same fixture inputs against the candidate.
4. Stop. Do not write `verification.md` or the pull request description.

## Disputes

If an acceptance test contradicts the spec, or cannot pass without breaking another scenario, write it in `specs/NNN-slug/disputes.md`: the test, the scenario line, and what conflicts. Then stop. Never special-case the code to satisfy the test.

## Rules

- No skip markers, no branches that detect a test, no weakened assertions. The verifier scans for them.
- No change that no scenario asks for. If the plan needs something extra, it is in the plan.
- A new direct dependency must meet the adoption bar. Name it and its evidence in your commit message.
- A new suppression comment cites the rule id and the reason.

## Hand-off

Return local commits with the trailers in [README.md](README.md), with `Role: implementer`.
