# 003. Organizations and workspaces: plan

## What enters

| Kind | Enters |
|---|---|
| Operations | `POST /api/v1/organizations`, `GET /api/v1/workspaces`, `GET /api/v1/workspaces/{workspaceId}`, `PATCH /api/v1/workspaces/{workspaceId}`. `GET /api/v1/me` now fills `organizations` and `workspaces`. |
| Screens | Onboarding, the workspace overview at `/o/{organization}/w/{workspace}`, the rename control |
| Commands | `aperture dev seed personas`, `aperture dev seed reset`; `aperture auth whoami` shows workspaces; `aperture dev up` seeds |
| Containers | Keto |
| Tables | Four in `tenancy` |

## Contract

Marked `x-spec: "003"` in [openapi/core-api.yaml](../../openapi/core-api.yaml). Every write needs the `X-Aperture-Client` header.

| Operation | Required role | Not a member | Lacks the role |
|---|---|---|---|
| `POST /api/v1/organizations` | Any signed-in identity. Creates the organization and its first workspace in one transaction; the caller owns both. | n/a | n/a |
| `GET /api/v1/workspaces` | Any signed-in identity | n/a | n/a |
| `GET /api/v1/workspaces/{workspaceId}` | Any workspace role | 404 | n/a |
| `PATCH /api/v1/workspaces/{workspaceId}` | Workspace owner or admin | 404 | 403 |

Only owners exist until spec 004, so the 403 on the rename is first reachable there.

## Schema

| Table | Columns that matter | Workspace rule |
|---|---|---|
| `organizations` | `id`, `slug` unique across the install, `name` | Exempt |
| `organization_memberships` | `organization_id`, `identity_id`, `role` (`owner`, `admin`); unique on the pair | Exempt |
| `workspaces` | `id`, `organization_id`, `slug` unique within the organization, `name`, `default_locale` | Exempt |
| `memberships` | `workspace_id`, `identity_id`, `role` (`owner`, `admin`, `member`, `viewer`); unique on the pair | Row-level security, with the identity clause of ADR 0005 |

A slug is derived from the name when the request gives none. A name that yields no slug is refused with 400.

## Seeding

`seeds/personas.yaml` gains, per persona, the organization and workspace it creates. `aperture dev seed personas` calls the API as the personas: `owner@acme` creates Acme with Acme Shop, `agency@orbit` creates Orbit with Globex. It writes no SQL.

`aperture dev seed reset` empties the `tenancy` tables through a development-only path and seeds again. The acceptance harness calls it after each scenario tagged `@changes-seed`, and once before a run. A check fails a test that changes seeded data without the tag: the seeded state is compared at the end of the run.

## Checks this spec switches on

| Check | Asserts |
|---|---|
| Authorization matrix | Generated from the OpenAPI file and the seeded memberships: every operation, called by every persona against every seeded organization and workspace, returns the status the contract gives |
| Schema test | Every non-exempt table has `workspace_id NOT NULL` and a forced row-level security policy |
| Row-level security as the runtime role | Connected as the role `core-api` runs with: a read and a write across workspaces are refused, a query with no workspace and no identity set returns nothing, and one identity cannot read another's memberships |
| One transaction | When creating the workspace fails, no organization remains |
| Keto parity | For every persona, Keto and the membership tables give the same answer; the reconciler repairs a tuple removed by hand |
| Cross-site requests | A form post to a write operation is refused |
| Reset is not shipped | The reset path does not exist in a release build or in deployed configuration |

## Verify before implementing

| Claim | If false |
|---|---|
| A row-level security policy can admit a row by workspace setting or by identity setting, with both set per transaction | Split the identity-scoped reads into a function the runtime role may execute and nothing else |
| Spring Modulith's event listener can write to Keto after commit, and a missed write is repaired by the reconciler | Write the tuple from the reconciler only, on a short schedule |

## Order of work

1. The spikes above.
2. The four tables, the two database roles, the schema test.
3. The four operations and the authorization matrix.
4. Seeding and reset.
5. The web app screens.
6. Keto projection, reconciler and parity check.
7. `aperture auth whoami` with workspaces.
