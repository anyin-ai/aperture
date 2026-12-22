# Contributing to Aperture

Every change, from people or agents, follows the rules in [AGENTS.md](AGENTS.md). Use conventional commit messages.

## A feature is three pull requests

| Pull request | Contains | Merges when |
|---|---|---|
| Spec | `specs/NNN-slug/spec.md` and `plan.md`, contract changes, new glossary words | The maintainer approves the scenarios |
| Test | One black-box test per scenario and private fixtures in the new suite | Owner repeats discovery and RED on the current base and approves the exact pending Git tree |
| Delivery | Code, then a separate verifier's verdict, held-out tests and packet | Required and new cases pass, evidence is current and the owner approves |

Use four independent sessions. Follow the [role instructions](docs/agents/README.md) for exports, review, trailers and handoff. Agents return local commits or a test patch. The separate `anyin-dev` publisher handles branch and PR writes. The owner reviews, approves and merges, preserving history.

Only 000 was exempt from RED. [ADR 0014](docs/adr/0014-delivery-checks.md) requires independent RED for 001 after owner-reviewed alignment. Run `pnpm --dir "$GRADE/tools/delivery" run review` with the [documented inputs](specs/001-delivery-tooling/plan.md#review-command). During alignment this enumerates commits and paths. Review decisions remain manual until the owner activates the delivered checks separately.

## Small changes: Tier 0

A change that alters nothing a scenario asserts is Tier 0: documentation, a configuration value, wording, a dependency update. It is one pull request with no spec, and its commits end with `Role: maintainer`. It merges when the checks pass and the maintainer has read the outcome. If it changes what a person can observe, it needs a scenario.

## Protected paths

Read [the base policy](quality/roles.yaml) before changing files. [CODEOWNERS](.github/CODEOWNERS) routes protected changes for full owner review. Keep policy, CI, shared runner setup and dispute approvals in separate maintenance PRs. Pending and required suites include all support files. Supersede by adding replacements; a repair requires prior owner consent for the exact old blob and fresh proof.

## Pull requests from outside

Welcome. Open an issue first for anything larger than a fix, so the scenarios can be agreed before work starts. Checks on a pull request from a fork run without secrets.

Do not put customer names, internal addresses, credentials or unreleased pricing in an issue, a commit, a branch name or a screenshot.
