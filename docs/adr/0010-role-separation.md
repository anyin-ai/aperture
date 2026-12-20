# 0010. Role separation is mechanical

Status: accepted. On approval [0014](0014-delivery-checks.md) supersedes the role commands, lock-based state, path exceptions and publishing rules below. The [001 plan](../../specs/001-delivery-tooling/plan.md) governs exports, Git baselines, App and owner authority and verification after base updates. Keep the four roles, three feature PRs, trailers and independent Tier 2 family.

## Context

ADR 0003 says a feature passes through four roles, each in a separate session: spec author, test author, implementer, verifier. A prompt that says "do not read the implementation" is a request, and a session that plays two roles leaves no trace. The roles should also be free to run in different coding agents and on different models, chosen per step: the strongest model for the spec, a fast one for the implementation, another family for the verifier. So the separation cannot depend on any one agent's features.

## Decision

**A role is a pull request, not a promise.** A feature is three pull requests, merged in order. Each belongs to exactly one spec.

| Pull request | Role | May change | Gate before merge |
|---|---|---|---|
| Spec | Spec author | `specs/NNN-slug/spec.md` and `plan.md`, the glossary, contracts in `openapi/` and `proto/`, ADRs | The human approves the scenarios. Merging is the approval. |
| Test | Test author | `tests/acceptance/NNN-slug/`, `specs/NNN-slug/acceptance.lock` | `scenario-trace`, and the RED proof on every new test |
| Delivery | Implementer, then verifier | Implementer: product code and its own tests. Verifier: `specs/NNN-slug/verification.md`, held-out tests, the description | The scorecard, then the human reads the review packet |

**Tier 0 needs no spec.** A change that alters nothing a scenario asserts is one maintenance pull request: documentation, a configuration value, wording, a dependency update, a rule or an ADR. Its commits carry `Role: maintainer` and no `Spec`. It may not touch a spec's scenarios, an acceptance test, a lock, a verification or a contract. It merges when the checks pass and the maintainer has read the outcome; a change to a protected path is read in full. A dependency bot's pull request is Tier 0.

**A spec has a state, read from its files.**

| State | Recognised by | What the checks require |
|---|---|---|
| Approved | `spec.md` on `main`, no lock | The scenarios are well-formed. No tests are expected yet. |
| Tested | `acceptance.lock` on `main` | Exactly one test per scenario. The tests are pending: they are not part of the required suite. |
| Delivered | `verification.md` on `main` | The tests pass and are part of the required suite. Its contract operations are checked for drift. |

Because each stage merges before the next starts, the checks compare a pull request with `main`, not with what a commit says about itself:

- A pull request that changes a path outside its role's paths for its own spec fails. `quality/roles.yaml` holds the paths, with the spec's folder as a variable. The check reads it from the merge base (ADR 0009).
- A delivery pull request that changes an acceptance test or a lock fails, because the files differ from `main`.
- A contract operation belongs to a spec (`x-spec` in the OpenAPI file). It is *planned* until that spec is delivered. The drift check ignores planned operations on `main` and requires them in the delivery pull request.

**Every role commit carries trailers:**

```
Spec: 002
Role: implementer
Session: <an id unique to the agent session>
Agent: <the coding agent>
Model: <the model id>
```

`aperture dev role check` fails when:

- a commit has no `Role`, or a commit outside a maintenance pull request has no `Spec` or names a spec other than the pull request's;
- a maintenance pull request touches a path Tier 0 may not;
- a commit changes a path its role may not write;
- two roles share a `Session`;
- a delivery has no verifier commit, or its `verification.md` does not name, as the commit verified, the last commit that changes anything outside the verifier's own paths. Who made that commit and which role it carries do not matter: an implementer fix, a maintainer commit and a merge of the base branch all change what is delivered;
- for Tier 2, the verifier's model family equals the implementer's.

**A role sees only what it may read.** `aperture dev role start <role> <spec>` prepares the session's directory and prints the line to start any agent with.

- The test author gets an export of its read paths into a fresh directory that holds no history of anything else, a stack started from `main`, and an `aperture` binary built from `main`. Its result is taken back as a patch limited to its write paths.
- The verifier gets a clean clone of the delivery branch and a clean stack.
- The spec author and the implementer get a normal worktree.

Until spec 001 is delivered, `docs/agents/README.md` gives the same steps as plain commands.

**Any agent, any model.** A session is started with one line: read `AGENTS.md` and `docs/agents/<role>.md`, then work on spec NNN. Role prompts are plain Markdown and rely on no agent-specific feature. Hand-off is only through files in the repository, never through a transcript.

## What this enforces, and what it records

| Property | Status |
|---|---|
| A role changes only its own paths, in its own spec | Enforced by comparing with `main` |
| Tests exist and are proven RED before implementation | Enforced: the test pull request merges first |
| The implementer cannot weaken an acceptance test | Enforced: any difference from `main` fails |
| The test author cannot open the implementation | Enforced by the export: the files are not in its directory. An agent with network access to the repository could still fetch them, so the session's network is the remaining gap. |
| A delivery has a verification of its final commit | Enforced: the check requires it |
| Implementer and verifier are different sessions, agents or models | Recorded in trailers and checked for consistency. Self-declared: one git identity cannot prove it. |
| Protected paths need the maintainer | Enforced: agents open pull requests as the GitHub App, so the maintainer approves as code owner and no agent can approve or merge its own change. This holds only while agent sessions do not hold the maintainer's login. |

**Agents act as a GitHub App.** Every agent session pushes and opens pull requests as the organization's GitHub App `anyin-dev`, with a one-hour token limited to this repository. The App may write contents, pull requests and workflows, and nothing else. The maintainer's account approves and merges. GitHub refuses an approval from a pull request's author, so the code-owner review is a real second identity.

One App serves every role, so the implementer and the verifier still share an identity. That row stays recorded: the maintainer confirms, before merging a delivery, that the verifier ran in its own session. It becomes enforced with one App per role, which is only worth doing once the two roles run in environments that each hold one key.

## Alternatives considered

- **One pull request, roles as commits.** Fewer pull requests, but every rule would rest on self-declared trailers.
- **A workflow engine that launches the agents.** Rejected for now: it ties the pipeline to one agent's interface. The hand-off through files works with any of them.
- **Role prompts only.** Rejected: not checkable.
- **A sparse checkout for the test author.** The first design. Rejected after review: it hides files from the working tree while the repository still holds them.
- **Requiring pending tests to keep failing on `main`.** The first design. Rejected after review: a later feature can legitimately make one pass.

## Consequences

- Three pull requests per feature. The test pull request is small and merges on green checks plus a glance.
- `main` carries pending acceptance tests for specs in flight. They are outside the required suite and never block a merge.
- A test changes only by superseding or by repair (ADR 0009), each through a test pull request, never through a commit on a delivery branch.
- The human can change agent and model per step without touching the repository.
- A verification is void as soon as the delivery changes, so the base branch is merged in before the verifier starts, not after.
- The first delivery (spec 000) showed why the rule names every commit and not only the implementer's: after its verification, two implementer fixes, a maintainer commit to the CI workflow and a merge of the base branch all landed. The original 001 `@AC-30` covered only implementer commits. Until the wider check is required, the maintainer checks the full history by hand.
