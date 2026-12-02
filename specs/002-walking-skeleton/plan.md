# 002. Walking skeleton: plan

## What enters

| Kind | Enters |
|---|---|
| Containers, always | Oathkeeper, Keto |
| Containers, test mode | The test issuer (mock-oauth2-server), the persona switcher |
| Containers, `--auth ory` | Kratos, Mailpit |
| Module | `tenancy` in `core-api`, with its schema and migrations |
| Web app | Sign-in, sign-up and sign-out screens (Ory Elements), onboarding, overview, workspace switcher, `/status` |
| CLI | `dev seed personas`, `dev login --as`, `auth whoami|status|logout`, `admin doctor` |
| Files | `seeds/personas.yaml`, `deploy/ory/`, `deploy/compose/auth-test/` |
| Checks | Mutation testing for the web app |

Not entering: Hydra, Redpanda, Temporal, ClickHouse, S3, Python, Go, `proto/`.

## Contract

Eight operations in [openapi/core-api.yaml](../../openapi/core-api.yaml), marked `x-spec: "002"`. Each names its required role in `x-required-role`.

| Operation | Required role | Not a member | Lacks the role |
|---|---|---|---|
| `GET /api/v1/me` | Any signed-in identity | n/a | n/a |
| `GET /api/v1/workspaces` | Any signed-in identity | n/a | n/a |
| `POST /api/v1/organizations` | Any signed-in identity | n/a | n/a |
| `POST /api/v1/organizations/{id}/workspaces` | Organization owner or admin | 404 | n/a: both organization roles may |
| `GET /api/v1/workspaces/{id}` | Any workspace role | 404 | n/a |
| `PATCH /api/v1/workspaces/{id}` | Workspace owner or admin | 404 | 403 |
| `GET /api/v1/workspaces/{id}/members` | Workspace owner or admin | 404 | 403 |
| `POST /api/v1/workspaces/{id}/memberships` | Workspace owner | 404 | 403 |

The contract names the path parameters `organizationId` and `workspaceId`; `{id}` here is shorthand. Every write needs the `X-Aperture-Client` header. The web app signs in with the session cookie and the command line with a bearer token.

## Schema

Schema `tenancy`, owned by `core-api`.

| Table | Columns that matter | Workspace rule |
|---|---|---|
| `organizations` | `id`, `slug` unique, `name` | Exempt |
| `organization_memberships` | `organization_id`, `identity_id`, `role` (`owner`, `admin`); unique on the pair | Exempt |
| `workspaces` | `id`, `organization_id`, `slug` unique across the install, `name`, `default_locale` | Exempt |
| `memberships` | `workspace_id`, `identity_id`, `role` (`owner`, `admin`, `member`, `viewer`); unique on the pair | Row-level security |
| `identities` | `id`, `email`. Written when a token shows an email not yet stored. | Exempt |

Primary keys are UUIDv7. Every timestamp is `timestamptz`.

## Seeding

`seeds/personas.yaml` holds, per persona, an id and an email on a reserved domain (`owner@acme.example`), and the memberships in the spec. It holds no password.

`aperture dev seed personas` calls the API as the personas. First every persona calls `GET /api/v1/me` once, which records its identity. Then, in this order: `owner@acme` creates Acme and Acme Shop and adds the three Acme personas and `agency@orbit`; `agency@orbit` creates Orbit and Globex and adds `analyst@globex`. It writes no SQL. With `--auth ory` it first creates the Kratos identities, already verified, and writes generated passwords to untracked local state.

## Checks this spec switches on

| Check | Asserts |
|---|---|
| Authorization matrix | Generated from the OpenAPI file and the persona memberships: every operation, called by every persona against every seeded organization and workspace, returns the status the table above gives. Seeded memberships are restored between tests. |
| Schema test | Every non-exempt table has `workspace_id NOT NULL` and a row-level security policy |
| Keto parity | For every persona, Keto and the membership tables give the same answer |
| Rule template | The two Oathkeeper rule files differ only in their list of authenticators |
| No test issuer in deployed config | A policy check on rendered config; `aperture admin doctor` at run time |
| Claim shape | A token minted from the test issuer and one from Kratos have the same claim names, scopes and client kind, and the same `sub` and `email` for one persona. Timestamps and token ids are excluded. |
| Cross-site requests | A form post to a state-changing operation is refused |
| Contract drift | The export from the running `core-api` matches the OpenAPI file for delivered operations, compared after normalizing and ignoring `x-spec` and `x-required-role` |
| Row-level security as the runtime role | Connected as the role `core-api` runs with: a read and a write across workspaces are refused, and a query with no workspace set returns nothing |
| Both modes | For this spec only, the whole acceptance suite runs in test mode and with `--auth ory`. AC-17 and AC-18 run only with `--auth ory`. |

## Verify before implementing

| Claim | If false |
|---|---|
| The test issuer can sign tokens under a fixed, reserved issuer name that Oathkeeper fetches keys from | Choose another test issuer |
| Oathkeeper's `jwt` authenticator reads the token from a cookie | The switcher sets a bearer token through the web app's middleware |
| Kratos lets the seed choose an identity's id, so it equals the test issuer's `sub` | Key memberships on a persona id that both map to |
| Ory Elements and the Next.js middleware work against self-hosted Kratos on one origin, with no build-time public variable | Use the separate reference self-service UI for this spec: one more container and its routes |
| One Oathkeeper template can read a verified email from both the Kratos session and the test issuer's token | The test issuer emits the claim in the Kratos shape; if it cannot, the template takes the claim path as a second variable |
| Kratos accepts emails on a reserved domain without a verification step blocking sign-in | Seed identities as already verified |
| The Rust client generator accepts the OpenAPI version of the contract | Write the contract in the version it accepts |

Record each answer in ADR 0006 before the implementer starts.

## Order of work

1. The spikes above.
2. The tenancy schema and module, with the schema test.
3. The eight operations and the authorization matrix.
4. Oathkeeper with the rule template, the test issuer and the persona switcher.
5. Seeding and `dev login --as`.
6. The web app screens.
7. Keto projection, reconciler and parity check.
8. Kratos, Mailpit and `--auth ory`.
9. The CLI `auth` commands and `admin doctor`.
