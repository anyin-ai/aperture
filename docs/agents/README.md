# Delivery roles

A feature is delivered by four roles in separate agent sessions. The reasons are in [ADR 0003](../adr/0003-agent-delivery.md), [ADR 0009](../adr/0009-delivery-tooling.md) and [ADR 0010](../adr/0010-role-separation.md). This page is how to run one.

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

It prepares the session's directory and prints the start line. Until then, do the same by hand.

**Spec author, implementer:** a normal worktree from `main`.

```
git fetch origin
git worktree add ../aperture-<role>-<NNN> -b <spec|impl>/<NNN-slug> origin/main
```

**Test author:** a directory that holds only what the role may read, with no history of anything else. The human prepares it, starts the stack from `main` in a normal checkout, and puts a binary built from `main` on the path.

```
git fetch origin
mkdir ../aperture-test-<NNN>
git archive origin/main AGENTS.md README.md docs specs openapi quality tests/acceptance | tar -x -C ../aperture-test-<NNN>
```

Add `proto` and `seeds` to the list once they exist. When the session ends, the human copies `tests/acceptance/<NNN-slug>/` and `specs/<NNN-slug>/acceptance.lock` from that directory into a `test/<NNN-slug>` branch and commits them with the session's trailers. Nothing else is copied.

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
Spec: <NNN>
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

## Before merging a delivery

The maintainer checks these by hand until a check does it. Spec 001's `role check` covers the first three for implementer commits only.

1. `specs/<NNN-slug>/verification.md` exists and its verdict is pass for every scenario.
2. The commit it names as verified is the last commit that changes anything outside the verifier's paths. This command must print nothing:

   ```
   git log --format='%h %s' <verified-commit>..HEAD -- . ':!specs/<NNN-slug>/verification.md' ':!tests/verifier/<NNN-slug>'
   ```

   A merge of the base branch counts. If it brought changes in, it is listed by:

   ```
   git log --merges --format='%h %s' <verified-commit>..HEAD
   ```

3. The verifier's commits carry a `Session` no other role of this spec uses, and for Tier 2 a model of another family than the implementer's.
4. The pull request description is the review packet and names the same verified commit as `verification.md`.
5. The spec on the branch equals the spec on `main`: every Then line of every scenario has a step in its test.

If any of these fails, the delivery goes back: to the implementer for a missing step, to the verifier for a stale verdict.

## When a role is stuck

| Situation | What the role does |
|---|---|
| The spec is ambiguous or contradicts itself | Stops and says so. The fix is a new spec pull request. |
| An acceptance test contradicts its scenario | The implementer records it in `specs/NNN-slug/disputes.md` and stops. If the maintainer accepts it, the test author repairs that one test in a repair pull request. |
| A later spec changes behavior an earlier test asserts | The spec lists the scenario under Supersedes. The test author adds a replacement; nobody edits the earlier test. |
| A failure is not the implementer's | The verifier routes it: SPEC, TEST or IMPL |
| A check or a threshold looks wrong | Stops and tells the human. Protected paths are changed only by the maintainer. |
