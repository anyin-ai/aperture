# 004. Invitations and roles: plan

## What enters

| Kind | Enters |
|---|---|
| Operations | `POST /api/v1/workspaces/{workspaceId}/invitations`, `GET /api/v1/invitations`, `POST /api/v1/invitations/{invitationId}/accept`, `GET /api/v1/workspaces/{workspaceId}/members` |
| Screens | The member list and the invite form on the overview, the pending invitation after sign-in, the workspace switcher |
| Commands | None. `aperture dev seed personas` also creates and accepts the seeded invitations. |
| Tables | `invitations` in `tenancy` |

No container enters.

## Contract

Marked `x-spec: "004"` in [openapi/core-api.yaml](../../openapi/core-api.yaml).

| Operation | Required role | Not a member | Lacks the role |
|---|---|---|---|
| `POST /api/v1/workspaces/{workspaceId}/invitations` | Workspace owner | 404 | 403 |
| `GET /api/v1/workspaces/{workspaceId}/members` | Workspace owner or admin. Also lists pending invitations. | 404 | 403 |
| `GET /api/v1/invitations` | Any signed-in identity. Returns the pending invitations for the caller's verified email. | n/a | n/a |
| `POST /api/v1/invitations/{invitationId}/accept` | The invited identity. Anyone else gets 404. | n/a | n/a |

The rename from spec 003 becomes reachable with every role here, so its 403 is tested in this spec.

## Schema

| Table | Columns that matter | Workspace rule |
|---|---|---|
| `invitations` | `workspace_id`, `email`, `role`, `invited_by`, `status` (`pending`, `accepted`), `expires_at`; one pending invitation per workspace and email | Row-level security, plus a clause that admits a row whose email equals the transaction's verified email |

Accepting an invitation writes the membership and marks the invitation accepted in one transaction.

## Seeding

`seeds/personas.yaml` gains the invitations. After the organizations of spec 003: `owner@acme` invites `admin@acme`, `analyst@acme`, `viewer@acme` and `agency@orbit`, and each accepts; `agency@orbit` invites `analyst@globex`, who accepts. All through the API.

## Checks this spec switches on

| Check | Asserts |
|---|---|
| Authorization matrix | Now over all seven personas and four roles: every operation of specs 002 to 004 returns the status its contract gives |
| No direct add | No operation creates a membership except creating a workspace and accepting an invitation |
| No account oracle | Creating an invitation returns the same status and body shape for an email with and without an account |
| Invitation scope | An identity cannot list or accept an invitation for another email, including with an unverified email |
| Keto parity | Still holds after an acceptance |

## Verify before implementing

| Claim | If false |
|---|---|
| The internal token's email is the verified address in both sign-in modes | Read the verified flag from the session in `core-api` before matching an invitation |

## Order of work

1. The `invitations` table and its policy.
2. The four operations, extending the authorization matrix.
3. Seeding with invitations.
4. The web app: member list, invite form, pending invitation, workspace switcher.
