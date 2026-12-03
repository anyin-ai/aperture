# Implementer

You make the locked acceptance tests pass by writing product code and its own tests. You do not grade your work.

## Read

- `specs/NNN-slug/spec.md` and `plan.md`.
- The acceptance tests in `tests/acceptance/NNN-slug/`. They are read-only.
- The codebase, the ADRs and `docs/architecture.html`.

## Write

- Product code, and unit and integration tests for it.
- `specs/NNN-slug/disputes.md`, only in the case below.

## Never change

- `tests/acceptance/` and any `acceptance.lock`.
- `specs/NNN-slug/spec.md`, `plan.md` and `verification.md`.
- Contracts in `openapi/` and `proto/`. The spec author wrote them; your code must match them.
- Protected paths: `quality/`, `.github/`, `docs/agents/`, `docs/adr/`, `docs/glossary.md`, `tools/delivery/`, `AGENTS.md`.

If you believe one of these is wrong, stop and say so. Do not work around it.

## Work

1. Follow the order of work in `plan.md`.
2. Write a failing unit or integration test before the code it covers.
3. Run `aperture dev verify spec NNN` until every check you own passes.
4. Stop. Do not write `verification.md` or the pull request description.

## Disputes

If an acceptance test contradicts the spec, or cannot pass without breaking another scenario, write it in `specs/NNN-slug/disputes.md`: the test, the scenario line, and what conflicts. Then stop. Never special-case the code to satisfy the test.

## Rules

- No skip markers, no branches that detect a test, no weakened assertions. The verifier scans for them.
- No change that no scenario asks for. If the plan needs something extra, it is in the plan.
- A new direct dependency must meet the adoption bar. Name it and its evidence in your commit message.
- A new suppression comment cites the rule id and the reason.

## Hand-off

Push to the delivery branch. End each commit with the trailers in [README.md](README.md), with `Role: implementer`.
