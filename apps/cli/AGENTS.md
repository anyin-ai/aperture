# aperture CLI

The `aperture` command a person runs. Spec 000 gives it `dev up`, `dev down`, `dev status` and `dev logs`, which drive the Compose project in `deploy/compose/` and build the images with Bazel.

## Check

```
bazel test //apps/cli/...
cargo test -p aperture-cli
```

The binary tests in `tests/cli.rs` run under both.

## Run

`./aperture` at the repository root builds the CLI with Bazel and runs it with the given arguments.

## Configuration

Keys are declared in `src/settings.rs` and loaded by `//libs/rust/platform` from flags, `APERTURE_*` variables and `$XDG_CONFIG_HOME/aperture/cli.yaml`. `dev up` writes a generated `POSTGRES_PASSWORD` to `deploy/config/.env` (git-ignored) the first time it runs.
