# 0005. Tenancy and authorization

Status: accepted

## Context

A person can belong to several workspaces in several organizations, with a different role in each, and roles change. An earlier draft put `workspace_id` and `role` into the token the edge signs. The edge cannot know either: `GET /api/v1/me` spans workspaces, and a role copied into a token is stale the moment a membership changes. The same draft named three places as the source of a role (the token, a Postgres row, a Keto tuple) and none as the authority. Its rule "every row carries `workspace_id`" failed on its own tables.

## Decision

- **Shape.** An organization owns workspaces. A membership gives one identity one role in one workspace: `owner`, `admin`, `member` or `viewer`. An organization membership gives one identity `owner` or `admin` in one organization.
- **Consent.** A person becomes a member in two ways only: by creating the workspace, or by accepting an invitation addressed to their verified email. No operation adds a member directly. Creating an invitation answers the same way whether or not the email has an account.
- **The workspace is in the path.** Every workspace-scoped route is `/api/v1/workspaces/{id}/...`. The server keeps no "selected workspace".
- **`core-api` decides.** `tenancy.memberships` and `tenancy.organization_memberships` are the only authority. Each request does one indexed lookup. Not a member: 404. A member without the required role: 403. Clients read roles from `GET /api/v1/me`.
- **Machine callers use the same table.** An API key is an identity of issuer kind `api_key` with a membership in one workspace and one of the four roles; the owner who creates it chooses the role, and the default is `viewer`. Revoking the key deletes the membership. `x-required-role` is the only authorization vocabulary: the token's `scopes` never grant or refuse an operation. A service acting for a person is not a member; it presents `acting_for`, the one recorded exception, and `core-api` re-checks that person's membership (ADR 0006).
- **Keto is deferred.** No Keto container, listener or reconciler runs until the first spec that shares a single object. That spec adds Keto as a projection of the membership tables, written idempotently after commit and repaired by a reconciler, with a test that Keto and the tables agree for every persona. Until then nothing reads or writes Keto.
- **The workspace column, precisely.** Every table has `workspace_id NOT NULL`, including child tables, except a named list: `organizations`, `organization_memberships`, `workspaces`, `identities`, global reference tables and framework tables. Postgres row-level security enforces it from a per-transaction setting. A schema test asserts every non-exempt table has the policy.
- **Two database roles.** A migration role owns the tables. `core-api` runs as a second role that owns nothing and cannot bypass row-level security, and the policies are forced, because Postgres does not apply a table's policies to its owner. The schema test connects as the runtime role and checks a read and a write across workspaces, and a query with no workspace set.
- **Identity-scoped queries** (`/me`, the caller's workspace list) are the second named exemption. The policy on `memberships` admits a row when its workspace matches the transaction's workspace setting or its identity matches the transaction's identity setting. Both settings come from the verified token and the path, set per transaction, never from a request body. Tests: with no identity set nothing is returned, and one caller cannot read another's memberships.
- **Slugs.** An organization's `slug` is unique across the install. A workspace's `slug` is unique within its organization, so two organizations may use the same workspace name. The web address of a workspace is `/o/{organization}/w/{workspace}`; the API uses ids.
- **Registration is open.** Whoever signs in without a workspace sees onboarding and owns the organization and workspace they create, in one transaction.

## Alternatives considered

- **Adding a member by identity id.** The first design, used for seeding. Rejected after review: it enrolls a person without consent and returns their email to the caller.
- **Workspace slugs unique across the install.** The first design. Rejected: two organizations could not both have a workspace called "marketing", and a refusal revealed other organizations' names.
- **Role and workspace in the token.** Rejected: the edge cannot produce them, and they go stale.
- **Keto as the authority.** Rejected for now: four fixed roles on one table do not need a relationship engine, and a membership row plus a Keto tuple is a dual write with no transaction.
- **Keto as a projection from the first milestone.** The first design, so the sync path was exercised early. Rejected after the authorization review of December 2026: it decided nothing, added an unauthenticated write API inside the stack, and was a dual write with no transaction. Object-level sharing still starts without a migration, because the projection is derived from the tables.
- **An API key as the owner of its workspace.** Rejected: every pipeline holding a key could manage members.
- **API keys authorized by `scopes`.** Rejected: a second vocabulary beside the role is a second authority.
- **A workspace header or a server-side selection.** Rejected: a request that omits it fails in ways a path cannot.

## Consequences

- A new endpoint never changes edge configuration.
- Seeding goes through the API, so it exercises the same authorization as a person.
- The authorization matrix needs no second path for API keys: a key is one more identity with a membership.
- Invitations have their own table, with the same row-level security plus a clause that admits a row whose email equals the caller's verified email.
- An organization's slug is visible to anyone who tries to take it. A workspace's is not.
- Every schema test and every authorization-matrix row is generated from the tables and the OpenAPI file, not written by hand.
