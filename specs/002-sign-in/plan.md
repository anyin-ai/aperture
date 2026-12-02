# 002. Sign-in: plan

## What enters

| Kind | Enters |
|---|---|
| Operations | `GET /api/v1/me` |
| Screens | Sign-in on the root page, the signed-in header with the person's email and sign-out, `/status`, the persona switcher at `/dev/login` |
| Commands | `aperture dev login --as`, `aperture auth whoami`, `aperture auth logout`; `aperture dev status` lists three more containers |
| Containers | Oathkeeper; the test issuer and the persona switcher in the test overlay |
| Module | `tenancy` in `core-api`, with one table |
| Files | `seeds/personas.yaml`, `deploy/ory/`, `deploy/compose/auth-test/` |
| Checks | Mutation testing for the web app |

Not entering: Keto, Kratos, Mailpit, Hydra.

## Contract

`GET /api/v1/me` in [openapi/core-api.yaml](../../openapi/core-api.yaml), marked `x-spec: "002"`. Any signed-in identity. Its `organizations` and `workspaces` lists are empty until spec 003.

The web app signs in with the session cookie and the command line with a bearer token.

## Schema

Schema `tenancy`, owned by a migration role. `core-api` runs as a second role that owns nothing and cannot bypass row-level security (ADR 0005).

| Table | Columns that matter | Workspace rule |
|---|---|---|
| `identities` | `id`, issuer kind, `sub`, `email`; unique on issuer kind and `sub`. Written when a token shows an identity not yet stored. | Exempt |

Primary keys are UUIDv7. Every timestamp is `timestamptz`.

## Personas

`seeds/personas.yaml` holds, per persona, a name and an email on a reserved domain. It holds no password and, in this spec, no memberships. The switcher and `dev login --as` read it. The test issuer signs a token whose `sub` is derived from the persona's name, so it is the same on every machine.

## Checks this spec switches on

| Check | Asserts |
|---|---|
| Route table | The rendered edge routes match the table in ADR 0006 and none overlap |
| Rule template | The Oathkeeper rules are rendered from the one template |
| No test issuer in deployed config | A policy check on rendered config fails on the issuer, the switcher route or trust in a test key |
| Local only | The test overlay's ports bind to the local machine |
| Claim shape | The internal token carries `sub`, `email`, scopes and the client kind, and nothing else |
| Contract drift | The export from the running `core-api` matches the OpenAPI file for delivered operations, compared after normalizing and ignoring `x-spec` and `x-required-role` |
| Credentials on a machine without a keyring | `dev login --as` stores its token in a private file, and `APERTURE_TOKEN` is accepted |

## Verify before implementing

| Claim | If false |
|---|---|
| The test issuer can sign tokens under a fixed, reserved issuer name that Oathkeeper fetches keys from | Choose another test issuer |
| Oathkeeper's `jwt` authenticator reads the token from a cookie | The switcher sets a bearer token through the web app's middleware |
| The test issuer can emit the email in the place a Kratos session carries it | The rule template takes the claim path as a second variable |
| The Rust client generator accepts the OpenAPI version of the contract | Write the contract in the version it accepts |
| A config loader can accept `APERTURE_TOKEN` for the command line while services refuse unknown `APERTURE_*` keys | Each deployable ignores keys on a short shared list |

Record each answer in ADR 0006 before the implementer starts.

## Order of work

1. The spikes above.
2. The `tenancy` schema with `identities`, and `GET /api/v1/me`.
3. Oathkeeper with the rule template and the route table.
4. The test issuer, the persona switcher and `seeds/personas.yaml`.
5. The web app: sign-in, the header, sign-out, `/status`.
6. The command line commands.
