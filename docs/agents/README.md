# Delivery roles

A feature is delivered by four roles in separate agent sessions. The reasons are in [ADR 0003](../adr/0003-agent-delivery.md) and [ADR 0010](../adr/0010-role-separation.md). This page is how to run one.

Any coding agent and any model can take any role. Nothing here depends on one agent's features.

## The sequence

| Step | Role | Pull request | Starts when | Ends when |
|---|---|---|---|---|
| 1 | [Spec author](spec-author.md) | Spec | A request exists | The human merges the spec |
| 2 | [Test author](test-author.md) | Test | The spec is on `main` | Every new test is proven RED, locked and merged |
| 3 | [Implementer](implementer.md) | Delivery | The tests are on `main` | Its checks pass and it stops |
| 4 | [Verifier](verifier.md) | Delivery | The implementer has stopped | `verification.md` and the review packet are written |

The human then reads the review packet and merges or sends it back.

## Starting a session

Once spec 001 is delivered:

```
aperture dev role start <role> <NNN>
```

It creates a worktree that holds only what the role may read, and prints the start line. Until then, do the same by hand.

**Spec author, implementer:** a normal worktree from `main`.

```
git fetch origin
git worktree add ../aperture-<role>-<NNN> -b <spec|impl>/<NNN-slug> origin/main
```

**Test author:** a worktree without the implementation.

```
git fetch origin
git worktree add ../aperture-test-<NNN> -b test/<NNN-slug> origin/main
cd ../aperture-test-<NNN>
git sparse-checkout set --no-cone '/*' '!/services/' '!/apps/' '!/libs/'
```

**Verifier:** a clean clone of the delivery branch, in a directory no other session has used, with a stack started from nothing.

```
git clone --branch impl/<NNN-slug> <repository-url> ../aperture-verify-<NNN>
```

Then open the agent of your choice in that directory and give it this one line:

> You are the `<role>` for spec `<NNN>`. Read `AGENTS.md` and `docs/agents/<role>.md`, then do that role's work and nothing else.

Start every role in a new session. Do not paste one session's transcript into another: the hand-off is the files in the repository.

## Commit trailers

Every commit made in a role ends with:

```
Role: <spec-author|test-author|implementer|verifier>
Session: <an id unique to this agent session>
Agent: <the coding agent>
Model: <the model id>
```

`Session` is any id the agent can state for this session and no other. If the agent has none, use the UTC start time of the session.

## Choosing agent and model

The repository does not fix them. Two rules do:

- No two roles of one feature share a session.
- For a Tier 2 spec, the verifier runs on a different model family than the implementer.

A sensible default is the most capable model for the spec, where a mistake costs the most, and a fast model for the implementation, where the tests catch mistakes.

## When a role is stuck

| Situation | What the role does |
|---|---|
| The spec is ambiguous or contradicts itself | Stops and writes the question under "Open questions" through a new spec pull request |
| An acceptance test contradicts the spec | The implementer records it in `specs/NNN-slug/disputes.md` and stops |
| A failure is not the implementer's | The verifier routes it: SPEC, TEST or IMPL |
| A check or a threshold looks wrong | Stops and tells the human. Protected paths are changed only by the maintainer |
