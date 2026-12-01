# 0010. Role separation is mechanical

Status: accepted

## Context

ADR 0003 says a feature passes through four roles, each in a separate session: spec author, test author, implementer, verifier. A prompt that says "do not read the implementation" is a request, and a session that plays two roles leaves no trace. The roles should also be free to run in different coding agents and on different models, chosen per step: the strongest model for the spec, a fast one for the implementation, another family for the verifier. So the separation cannot depend on any one agent's features.

## Decision

**A role is a pull request, not a promise.** A feature is three pull requests, merged in order:

| Pull request | Role | May change | Gate before merge |
|---|---|---|---|
| Spec | Spec author | `specs/NNN-slug/spec.md` and `plan.md`, the glossary, contracts in `openapi/` and `proto/`, ADRs | The human approves the scenarios. Merging is the approval. |
| Test | Test author | `tests/acceptance/NNN-slug/`, `specs/NNN-slug/acceptance.lock` | `scenario-trace`, and the RED proof on every new test |
| Delivery | Implementer, then verifier | Implementer: product code and its own tests. Verifier: `specs/NNN-slug/verification.md`, held-out tests, the description | The scorecard, then the human reads the review packet |

Because each stage merges before the next starts, the checks compare a pull request with `main`, not with what a commit says about itself:

- A test pull request that changes anything outside its paths fails.
- A delivery pull request that changes an acceptance test or a lock fails, because the files differ from `main`.
- A contract operation belongs to a spec (`x-spec` in the OpenAPI file). It is *planned* until that spec has a `verification.md` on `main`. The drift check ignores planned operations on `main` and requires them in the delivery pull request.
- On `main`, the acceptance tests of a delivered spec must pass and those of an undelivered spec must fail inside a Then step.

`quality/roles.yaml` holds the paths each role may read and write. The check reads it from the merge base (ADR 0009).

**Inside the delivery pull request** every commit carries trailers:

```
Role: implementer
Session: <an id unique to the agent session>
Agent: <the coding agent>
Model: <the model id>
```

`aperture dev role check` fails when a commit has no `Role`, when a commit changes a path its role may not write, when an implementer commit follows the final `verification.md`, or when two roles share a `Session`. For Tier 2 it also fails when the verifier's model family equals the implementer's.

**A role sees only what it may read.** `aperture dev role start <role> <spec>` creates a fresh git worktree with a sparse checkout limited to that role's read paths, and prints the line to start any agent with. The test author's worktree has no `services/`, `apps/` or `libs/`. The verifier starts from a clean clone of the delivery branch and a clean stack. Until spec 001 is delivered, `docs/agents/README.md` gives the same steps as plain git commands.

**Any agent, any model.** A session is started with one line: read `AGENTS.md` and `docs/agents/<role>.md`, then work on spec NNN. Role prompts are plain Markdown and rely on no agent-specific feature. Hand-off is only through files in the repository, never through a transcript.

## What this enforces, and what it records

| Property | Status |
|---|---|
| A role changes only its own paths | Enforced by comparing with `main` |
| Tests exist and fail before implementation | Enforced: the test pull request merges first |
| The implementer cannot weaken an acceptance test | Enforced: any difference from `main` fails |
| The test author cannot open the implementation | Enforced on the file system by the sparse worktree; an agent that runs git commands to widen it leaves the changed sparse set as evidence |
| Implementer and verifier are different sessions, agents or models | Recorded in trailers and checked for consistency. Self-declared: one git identity cannot prove it |
| The verifier did not see the implementer's transcript | By construction when they run in different agents; otherwise recorded |

To turn the recorded rows into enforced ones, give each role its own GitHub identity (a GitHub App or machine account per role) and require the verifier's identity as a reviewer in branch protection. That is deferred until the recorded form has failed once.

## Alternatives considered

- **One pull request, roles as commits.** Fewer pull requests, but every rule would rest on self-declared trailers.
- **A workflow engine that launches the agents.** Rejected for now: it ties the pipeline to one agent's interface. The hand-off through files works with any of them.
- **Role prompts only.** Rejected: not checkable.

## Consequences

- Three pull requests per feature. The test pull request is small and merges on green checks plus a glance.
- `main` carries failing acceptance tests for specs in flight. They are expected to fail, the check asserts that they do, and they never block a merge.
- A dispute (`disputes.md`) that needs a test change goes back through a new test pull request, not a commit on the delivery branch.
- The human can change agent and model per step without touching the repository.
