# core-api

The public API behind the edge (`openapi/core-api.yaml`), one Spring Boot deployable with its own Postgres schema. Spec 000 gives it the health endpoint and an empty Flyway baseline.

## Check

```
bazel test //services/core-api/...
```

`health_test` starts Postgres with Testcontainers, so it needs Docker.

## Build and run

- `bazel build //services/core-api:core_api_boot` builds the Spring Boot jar through `//tools/spring-boot` (ADR 0001).
- `bazel run //services/core-api:image_load` loads `aperture/core-api:dev` into Docker.

## Configuration

Keys are declared in `CoreApiConfig.SCHEMA` and loaded by `//libs/java/platform` from flags, `APERTURE_*` variables and `/etc/aperture/core-api.yaml`. Spring properties are derived from those keys; there is no other configuration surface.
