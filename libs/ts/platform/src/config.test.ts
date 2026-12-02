import { strict as assert } from "node:assert";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { z } from "zod";
import { ConfigError, defineSchema, envName, fileEnvName, flagName, loadConfig } from "./config.ts";

const schema = defineSchema({
  keys: [
    { name: "edge.port", public: true },
    { name: "database.url", secret: true },
    { name: "log.level" },
  ],
  defaults: { "edge.port": "8080", "log.level": "info" },
  shape: z.object({
    edge: z.object({ port: z.coerce.number().int().min(1).max(65535) }),
    database: z.object({ url: z.string() }),
    log: z.object({ level: z.string() }),
  }),
});

const db = { APERTURE_DATABASE_URL: "postgres://db/aperture" };

function yaml(body: string): string {
  const file = join(mkdtempSync(join(tmpdir(), "config-")), "config.yaml");
  writeFileSync(file, body);
  return file;
}

test("env names join segments with one underscore", () => {
  assert.equal(envName("database.url"), "APERTURE_DATABASE_URL");
  assert.equal(envName("edge.port"), "APERTURE_EDGE_PORT");
  assert.equal(envName("log.level"), "APERTURE_LOG_LEVEL");
});

test("flag names use dashes", () => {
  assert.equal(flagName("database.url"), "--database-url");
});

test("defaults apply when nothing is set", () => {
  const { config } = loadConfig(schema, { env: db });
  assert.equal(config.edge.port, 8080);
  assert.equal(config.log.level, "info");
});

test("a missing file is skipped", () => {
  const { config } = loadConfig(schema, { env: db, file: "/nonexistent/config.yaml" });
  assert.equal(config.edge.port, 8080);
});

test("file beats default", () => {
  const { config } = loadConfig(schema, { env: db, file: yaml("edge:\n  port: 9000\n") });
  assert.equal(config.edge.port, 9000);
});

test("env beats file", () => {
  const { config } = loadConfig(schema, {
    env: { ...db, APERTURE_EDGE_PORT: "9100" },
    file: yaml("edge:\n  port: 9000\n"),
  });
  assert.equal(config.edge.port, 9100);
});

test("flag beats env", () => {
  const { config } = loadConfig(schema, {
    env: { ...db, APERTURE_EDGE_PORT: "9100" },
    argv: ["--edge-port", "9200"],
  });
  assert.equal(config.edge.port, 9200);
});

test("flag with an equals sign", () => {
  const { config } = loadConfig(schema, { env: db, argv: ["--log-level=debug"] });
  assert.equal(config.log.level, "debug");
});

function secretFile(body: string): string {
  const file = join(mkdtempSync(join(tmpdir(), "secret-")), "db-url");
  writeFileSync(file, body);
  return file;
}

test("secret file names are the env name with _FILE", () => {
  assert.equal(fileEnvName({ name: "database.url", secret: true }), "APERTURE_DATABASE_URL_FILE");
  assert.equal(fileEnvName({ name: "edge.port" }), undefined);
});

test("a secret comes from the file its _FILE variable names", () => {
  const { config } = loadConfig(schema, {
    env: { APERTURE_DATABASE_URL_FILE: secretFile("postgres://db/aperture\n") },
  });
  assert.equal(config.database.url, "postgres://db/aperture");
});

test("a secret file keeps inner whitespace", () => {
  const { config } = loadConfig(schema, {
    env: { APERTURE_DATABASE_URL_FILE: secretFile(" a b\r\n\n") },
  });
  assert.equal(config.database.url, " a b");
});

test("a secret set both directly and by file fails", () => {
  assert.throws(
    () =>
      loadConfig(schema, {
        env: { ...db, APERTURE_DATABASE_URL_FILE: secretFile("postgres://db/aperture") },
      }),
    new ConfigError("set APERTURE_DATABASE_URL or APERTURE_DATABASE_URL_FILE, not both"),
  );
});

test("an unreadable secret file fails and names the variable", () => {
  assert.throws(
    () => loadConfig(schema, { env: { APERTURE_DATABASE_URL_FILE: "/nonexistent/db-url" } }),
    new ConfigError("cannot read the file /nonexistent/db-url named by APERTURE_DATABASE_URL_FILE"),
  );
});

test("a plain key has no _FILE variable", () => {
  assert.throws(
    () => loadConfig(schema, { env: { ...db, APERTURE_EDGE_PORT_FILE: "/run/secrets/port" } }),
    new ConfigError("unknown configuration variable APERTURE_EDGE_PORT_FILE"),
  );
});

test("a key sharing an env name with a secret _FILE variable is refused", () => {
  assert.throws(
    () =>
      defineSchema({
        keys: [{ name: "database.url", secret: true }, { name: "database.url_file" }],
        defaults: {},
        shape: z.object({}),
      }),
    new ConfigError(
      "keys database.url, database.url_file share the environment name APERTURE_DATABASE_URL_FILE",
    ),
  );
});

test("unrelated env is ignored", () => {
  const { config } = loadConfig(schema, { env: { ...db, HOME: "/root", APERTUREX: "1" } });
  assert.equal(config.edge.port, 8080);
});

test("unknown env key fails", () => {
  assert.throws(
    () => loadConfig(schema, { env: { ...db, APERTURE_EDGE_PROT: "1" } }),
    new ConfigError("unknown configuration variable APERTURE_EDGE_PROT"),
  );
});

test("a double underscore is not a known name", () => {
  assert.throws(
    () => loadConfig(schema, { env: { ...db, APERTURE_DATABASE__URL: "x" } }),
    ConfigError,
  );
});

test("unknown file key fails", () => {
  assert.throws(
    () => loadConfig(schema, { env: db, file: yaml("edge:\n  port: 9000\n  host: x\n") }),
    new ConfigError("unknown configuration key edge.host in file"),
  );
});

test("a secret in the file fails", () => {
  assert.throws(
    () => loadConfig(schema, { env: db, file: yaml("database:\n  url: postgres://db\n") }),
    ConfigError,
  );
});

test("a secret as a flag fails", () => {
  assert.throws(() => loadConfig(schema, { env: db, argv: ["--database-url", "x"] }), ConfigError);
});

test("an unknown flag fails", () => {
  assert.throws(() => loadConfig(schema, { env: db, argv: ["--edge-prot", "1"] }), ConfigError);
});

test("a missing required key fails", () => {
  assert.throws(
    () => loadConfig(schema, {}),
    new ConfigError("missing configuration key database.url (set APERTURE_DATABASE_URL)"),
  );
});

test("an invalid value fails", () => {
  assert.throws(
    () => loadConfig(schema, { env: { ...db, APERTURE_EDGE_PORT: "eighty" } }),
    ConfigError,
  );
});

test("only public fields are in the public values", () => {
  const { publicValues } = loadConfig(schema, { env: db });
  assert.deepEqual(publicValues, { "edge.port": "8080" });
});

test("a key marked secret and public is refused", () => {
  assert.throws(
    () =>
      defineSchema({
        keys: [{ name: "database.url", secret: true, public: true }],
        defaults: {},
        shape: z.object({}),
      }),
    ConfigError,
  );
});

test("keys sharing an env name are refused", () => {
  assert.throws(
    () =>
      defineSchema({
        keys: [{ name: "database.pool_size" }, { name: "database.pool.size" }],
        defaults: {},
        shape: z.object({}),
      }),
    ConfigError,
  );
});
