# aperture CLI

The `aperture` command a person runs. `dev up`, `dev down`, `dev status` and `dev logs` drive the Compose project in `deploy/compose/`. `dev spec`, `dev role`, `dev verify` and `dev doctor` exist only in development builds, behind the `development` feature, and only call `//tools/delivery`.

## Check

```
bazel test //apps/cli/... //tools/delivery/...
bazel build -c opt //apps/cli:aperture
pnpm install --frozen-lockfile --ignore-scripts --ignore-pnpmfile
cargo test -p aperture-cli -p aperture-delivery
cargo test -p aperture-cli --features development
```

The `aperture-delivery` and `--features development` (`tests/packet.rs`) Cargo tests require Node with native TypeScript support on `PATH` and the acceptance packages installed via `pnpm` (Corepack). Release builds (`bazel build -c opt`, `cargo build --release`) leave the `development` feature off. `tests/cli.rs` checks the command list in both modes.

## Run

`./aperture` at the repository root builds the CLI with Bazel and runs it with the given arguments.

## Configuration

Keys are declared in `src/settings.rs` and loaded by `//libs/rust/platform` from flags, `APERTURE_*` variables and `$XDG_CONFIG_HOME/aperture/cli.yaml`. `dev up` writes a generated `POSTGRES_PASSWORD` to `deploy/config/.env` (git-ignored) the first time it runs.
