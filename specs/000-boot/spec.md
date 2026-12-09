# 000. Boot

Milestone: M0a.

## Outcome

A developer with a clean checkout runs one command and gets a running stack: Postgres, the edge, `core-api` and the web app. The web app shows that `core-api` is reachable. Nothing else exists yet.

## Risk tier

Tier 1. No sign-in, no tenancy, no data.

## Delivery

This spec is under the bootstrap exemption in [ADR 0009](../../docs/adr/0009-delivery-tooling.md): the RED gate does not apply, because on an empty `main` every test fails with a setup error, and a human reads all of the code. Everything else applies. Its acceptance tests are written, one per scenario, and stay as the regression suite. A separate verifier session writes `verification.md`.

## Scope

- Bazel builds Java, Rust and TypeScript. No other toolchain.
- Docker Compose runs Postgres, Traefik, `core-api` and the web app.
- `core-api` answers `GET /api/v1/health`. It reports `ok` only when it can reach Postgres.
- The web app serves one page that shows the product name and the health of `core-api`.
- The `aperture` CLI has `dev up`, `dev down`, `dev status` and `dev logs`. A launcher at the repository root, `./aperture`, builds and runs it, so a clean checkout needs only Docker and the Bazel launcher. The scenarios write `aperture` for that launcher.
- The health check of the `core-api` container does not depend on Postgres, so the edge keeps routing to it when Postgres is down.
- CI builds and tests what a pull request affects. A pull request from a fork gets no secrets.

## Non-goals

- Sign-in, personas, organizations, workspaces. They arrive with specs 002 to 005.
- `aperture dev spec`, `verify`, `role` and `doctor`. They arrive with spec 001.
- `aperture dev run` for a native fast loop. It arrives with the first spec that needs it.
- Redpanda, ClickHouse, Temporal, S3, Ory, the Grafana stack, Python, Go, `proto/`.

## Supersedes

None.

## Scenarios

```gherkin
@AC-1 @persona-developer
Scenario: One command starts the stack
  Given a clean checkout and no Aperture container running
  When the developer runs "aperture dev up"
  Then the command exits with status 0
  And every Aperture container reports healthy
```

```gherkin
@AC-2 @persona-developer
Scenario: The web app shows that core-api is reachable
  Given the stack is running
  When the developer opens "http://localhost:8080/"
  Then the page shows "Aperture"
  And the page shows "core-api: ok"
```

```gherkin
@AC-3 @persona-developer
Scenario: The API answers through the edge
  Given the stack is running
  When the developer requests "GET http://localhost:8080/api/v1/health"
  Then the response status is 200
  And the response body has "status" equal to "ok"
```

```gherkin
@AC-4 @persona-developer
Scenario: Status lists every container
  Given the stack is running
  When the developer runs "aperture dev status"
  Then the output lists "postgres", "traefik", "core-api" and "web"
  And each is shown as "healthy"
```

```gherkin
@AC-5 @persona-developer
Scenario: Logs show one service
  Given the stack is running
  When the developer runs "aperture dev logs core-api"
  Then the output contains log lines from "core-api"
  And the output contains no log line from "web"
```

```gherkin
@AC-6 @persona-developer
Scenario: One command stops the stack
  Given the stack is running
  When the developer runs "aperture dev down"
  Then the command exits with status 0
  And no Aperture container is running
```

```gherkin
@AC-7 @persona-developer
Scenario: A taken port is named
  Given another process listens on port 8080
  When the developer runs "aperture dev up"
  Then the command exits with a non-zero status
  And the output names port 8080
  And the output says another port can be chosen with "--edge-port" or "APERTURE_EDGE_PORT"
```

```gherkin
@AC-8 @persona-developer
Scenario: The health check fails when Postgres is down
  Given the stack is running
  And the "postgres" container has been stopped
  When the developer requests "GET http://localhost:8080/api/v1/health"
  Then the response status is 503
  And the response body has "status" equal to "unavailable"
```

## Decisions recorded here

- **The local port.** The edge listens on 8080 by default. It is the config key `edge.port`. A taken port stops the command; it never picks another port by itself, because sign-in, tests and instructions rely on one known address.
- **Supported developer machines.** macOS and Linux with Docker. Windows only through WSL, untested.

## Open questions

None.
