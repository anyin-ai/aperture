# Contributing to Aperture

Every change, from people or agents, follows the rules in [AGENTS.md](AGENTS.md). Use conventional commit messages.

## A feature is three pull requests

| Pull request | Contains | Merges when |
|---|---|---|
| Spec | `specs/NNN-slug/spec.md` and `plan.md`, contract changes, new glossary words | The maintainer approves the scenarios |
| Test | One acceptance test per scenario and the lock | Every new test fails for the right reason |
| Delivery | The code, then the verifier's `verification.md` and review packet | The maintainer has read the review packet |

Each is written in its own session and in one role. [docs/agents](docs/agents/README.md) says how to start one and which commit trailers to add. The reasons are in [ADR 0010](docs/adr/0010-role-separation.md).

Specs 000 and 001 create the tooling that enforces this, so they are exempt from one gate, the proof that tests fail first, and are read in full. They still get a separate verifier.

## Small changes: Tier 0

A change that alters nothing a scenario asserts is Tier 0: documentation, a configuration value, wording, a dependency update. It is one pull request with no spec, and its commits end with `Role: maintainer`. It merges when the checks pass and the maintainer has read the outcome. If it changes what a person can observe, it needs a scenario.

## Protected paths

The files that define the rules need the maintainer's approval: `AGENTS.md`, `quality/`, `.github/`, `docs/agents/`, `docs/adr/`, `docs/glossary.md`, `tools/delivery/`, `tests/acceptance/` and the locks. They are listed in `.github/CODEOWNERS`.

## Pull requests from outside

Welcome. Open an issue first for anything larger than a fix, so the scenarios can be agreed before work starts. Checks on a pull request from a fork run without secrets.

Do not put customer names, internal addresses, credentials or unreleased pricing in an issue, a commit, a branch name or a screenshot.
