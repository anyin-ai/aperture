# 002. Sign-in: plan

## What enters

| Kind | Enters |
|---|---|
| Operations | `GET /api/v1/me` |
| Screens | Sign-in on the root page, the signed-in header with the person's email and sign-out, `/status`, the persona switcher at `/dev/login` |
| Commands | `aperture dev login --as`, `aperture auth whoami`, `aperture auth logout`; `aperture dev status` lists three more containers |
| Containers | Oathkeeper; the test issuer and the persona switcher in the test overlay |
| Module | `tenancy` in `core-api`, with one table |
| Files | `seeds/personas.yaml`, `deploy/ory/`, `deploy/compose/auth-test/`; the edge key set and the test issuer's key set, generated into untracked local state under `deploy/config/` |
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

## Internal token

The contract is in ADR 0006: `iss` the edge's issuer, `aud` `core-api`, `exp` 60 seconds after `iat`, a random `jti`, and `kid` in the header, plus `sub`, `email`, scopes and the client kind.

- **Keys.** `aperture dev up` generates two key sets when they are absent, the way it generates the Postgres password, written at mode 0600 and never tracked: the edge key set, which Compose mounts into Oathkeeper, and the test issuer's key set, which only the test overlay mounts. Neither is regenerated on a later `dev up`. A deployed install mounts the edge key set from a secret named by a `*_FILE` variable.
- **Verification in `core-api`.** `core-api`'s configuration holds the edge's issuer and the URL of Oathkeeper's key set endpoint, both public values. It caches keys by `kid` and fetches again on an unknown `kid`. It checks the signature under one pinned algorithm, then `iss`, `aud` and `exp`, and answers 401 to any failure. It writes `jti` to the request log.
- **Rotation.** Add a key to the edge key set, move it first, remove the old key after 60 seconds plus the cache lifetime. `@AC-14` proves the first step needs no restart of `core-api`.
- **Reaching `core-api` directly.** Scenarios 12 to 14 call `core-api` from a container on the stack's network, because only Traefik publishes a port.

## Personas

`seeds/personas.yaml` holds, per persona, a name and an email on a reserved domain. It holds no password and, in this spec, no memberships. The switcher and `dev login --as` read it. The test issuer signs a token whose `sub` is derived from the persona's name, so it is the same on every machine.

## Checks this spec switches on

| Check | Asserts |
|---|---|
| Route table | The rendered edge routes match the table in ADR 0006 and none overlap |
| Rule template | The Oathkeeper rules are rendered from the one template |
| No test issuer in deployed config | A policy check on rendered config fails on the issuer, the switcher route or trust in a test key |
| Local only | The test overlay's ports bind to the local machine |
| Claim shape | The internal token carries `iss`, `aud`, `exp`, `iat`, `jti`, `sub`, `email`, scopes and the client kind, and nothing else; `aud` is `core-api`, `exp` is 60 seconds after `iat`, and the header names a `kid` |
| Keys are private | The edge key set and the test issuer's key set are files at mode 0600, ignored by git, and appear in no tracked file, image or rendered deployed config |
| Contract drift | The export from the running `core-api` matches the OpenAPI file for delivered operations, compared after normalizing and ignoring `x-spec` and `x-required-role` |
| Credentials on a machine without a keyring | `dev login --as` stores its token in a private file, and `APERTURE_TOKEN` is accepted |

## Verify before implementing

| Claim | If false |
|---|---|
| The test issuer can sign tokens under a fixed, reserved issuer name that Oathkeeper fetches keys from | Choose another test issuer |
| Oathkeeper's `jwt` authenticator reads the token from a cookie | The switcher sets a bearer token through the web app's middleware |
| The test issuer can emit the email in the place a Kratos session carries it | The rule template takes the claim path as a second variable |
| Oathkeeper's `id_token` mutator sets `aud` and a 60-second lifetime, signs with the first key of a key set read from a file, and serves the public keys with their `kid` | Put the claims in the mutator's claim template; if the key endpoint is missing, `core-api` reads the public half from a mounted file and rotation needs its restart, recorded in ADR 0006 |
| The Rust client generator accepts the OpenAPI version of the contract | Write the contract in the version it accepts |
| A config loader can accept `APERTURE_TOKEN` for the command line while services refuse unknown `APERTURE_*` keys | Each deployable ignores keys on a short shared list |

Record each answer in ADR 0006 before the implementer starts.

## Order of work

1. The spikes above.
2. The `tenancy` schema with `identities`, and `GET /api/v1/me`.
3. Oathkeeper with the rule template and the route table; key generation in `aperture dev up`; token verification in `core-api`.
4. The test issuer, the persona switcher and `seeds/personas.yaml`.
5. The web app: sign-in, the header, sign-out, `/status`.
6. The command line commands.
