# 0005. Tenancy and authorization

Status: accepted

## Context

A person can belong to several workspaces in several organizations, with a different role in each, and roles change. An earlier draft put `workspace_id` and `role` into the token the edge signs. The edge cannot know either: `GET /api/v1/me` spans workspaces, and a role copied into a token is stale the moment a membership changes. The same draft named three places as the source of a role (the token, a Postgres row, a Keto tuple) and none as the authority. Its rule "every row carries `workspace_id`" failed on its own tables.

## Decision

- **Shape.** An organization owns workspaces. A membership gives one identity one role in one workspace: `owner`, `admin`, `member` or `viewer`. An organization membership gives one identity `owner` or `admin` in one organization.
- **The workspace is in the path.** Every workspace-scoped route is `/api/v1/workspaces/{id}/...`. The server keeps no "selected workspace".
- **`core-api` decides.** `tenancy.memberships` and `tenancy.organization_memberships` are the only authority. Each request does one indexed lookup. Not a member: 404. A member without the required role: 403. Clients read roles from `GET /api/v1/me`.
- **Keto is a projection.** A listener in the tenancy module writes each membership change to Keto idempotently. A reconciler repairs drift nightly and after seeding. Nothing decides from Keto until a feature shares a single object. A test asserts that Keto and the tables agree for every persona.
- **The workspace column, precisely.** Every table has `workspace_id NOT NULL`, including child tables, except a named list: `organizations`, `organization_memberships`, `workspaces`, `identities`, global reference tables and framework tables. Postgres row-level security enforces it from a per-transaction setting. A schema test asserts every non-exempt table has the policy.
- **Two database roles.** A migration role owns the tables. `core-api` runs as a second role that owns nothing and cannot bypass row-level security, and the policies are forced, because Postgres does not apply a table's policies to its owner. The schema test connects as the runtime role and checks a read and a write across workspaces, and a query with no workspace set.
- **Identity-scoped queries** (`/me`, the caller's workspace list) are the second named exemption. The policy on `memberships` admits a row when its workspace matches the transaction's workspace setting or its identity matches the transaction's identity setting. Both settings come from the verified token and the path, set per transaction, never from a request body. Tests: with no identity set nothing is returned, and one caller cannot read another's memberships.
- A workspace `slug` is unique across the install.

## Alternatives considered

- **Role and workspace in the token.** Rejected: the edge cannot produce them, and they go stale.
- **Keto as the authority.** Rejected for now: four fixed roles on one table do not need a relationship engine, and a membership row plus a Keto tuple is a dual write with no transaction.
- **No Keto until it is needed.** Considered and defensible. Kept as a projection so the sync path is exercised from the first milestone and object-level sharing can start without a migration.
- **A workspace header or a server-side selection.** Rejected: a request that omits it fails in ways a path cannot.

## Consequences

- A new endpoint never changes edge configuration.
- Seeding goes through the API, so it exercises the same authorization and the same Keto sync as a person.
- Invitations need their own table, because a membership needs an identity that exists. They arrive with the first spec that invites someone.
- Every schema test and every authorization-matrix row is generated from the tables and the OpenAPI file, not written by hand.
