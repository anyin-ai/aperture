# 000. Boot: plan

## What enters

| Kind | Enters |
|---|---|
| Toolchains | Bazel (bzlmod) with Java, Rust and TypeScript. TypeScript builds with pnpm, wrapped as Bazel targets. |
| Containers | Postgres, Traefik, `core-api`, web |
| Deployables | `services/core-api` (Spring Boot, Spring Modulith, no module yet), `apps/web` (Next.js), `apps/cli` (Rust, clap) |
| Libraries | `libs/java/platform`, `libs/rust/platform`, `libs/ts/platform`: config loading only |
| Deployment files | `deploy/compose/`, `deploy/traefik/`, `deploy/config/` |
| CI | One workflow: build and test affected targets, lint, secret scan |

Nothing else is created. A folder appears with the first file that belongs in it.

## Contract

`GET /api/v1/health` in [openapi/core-api.yaml](../../openapi/core-api.yaml), marked `x-spec: "000"`. No authentication.

## Schema

None. `core-api` connects to Postgres and runs an empty Flyway baseline, so the migration path exists before the first table.

## Configuration

The config loader for each of the three languages lands here, with the rules in `AGENTS.md`: one order, one key name, one underscore for nesting in environment variables, names derived from the schema and never parsed, a collision between two names in one schema refused at load (the `*_FILE` names included), an unknown `APERTURE_*` key fails. Each loader has a test that pins the rules. The first keys are `edge.port`, `database.url` and `log.level`.

## Checks this spec switches on

- Format, lint and types for Java, Rust and TypeScript.
- Secret scan and dependency vulnerability scan.
- Dependency direction: `core-api` domain code imports no adapter; no service imports another; the web app imports no service.
- `docker compose config` validates, and every container has a health check and a memory limit. The container health check is liveness; `GET /api/v1/health` is readiness.
- The acceptance tests in `tests/acceptance/000-boot/`.

Mutation testing, the scorecard and the review packet start with spec 001.

## Verify before implementing

| Claim | If false |
|---|---|
| The current Spring Boot and Spring Modulith releases are supported by springdoc, NullAway and PIT | Start one minor version back |
| A Spring Boot jar built by Bazel keeps its auto-configuration | Build a layered image another way and record it in ADR 0001 |
| Testcontainers runs inside `bazel test` | Tag those tests to run outside the sandbox, and say so |
| A maintained Rust config crate layers under clap and reads YAML without a banned YAML library | Record the exception in an ADR |
| The Rust tests that drive the binary run under both Bazel and Cargo | Run them under Cargo only, and say so |

Record each answer in the pull request description.

## Order of work

1. Run the checks above as throwaway spikes.
2. `MODULE.bazel`, the three toolchains, one trivial target per language, CI.
3. Config loaders and their tests.
4. `core-api` with the health endpoint and the Flyway baseline.
5. The web app page.
6. Compose and Traefik files.
7. The CLI commands and the `./aperture` launcher.
8. The acceptance tests, one per scenario.
