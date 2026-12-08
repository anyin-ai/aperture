import { readFileSync, existsSync } from "node:fs";
import { parse } from "yaml";
import type { z } from "zod";

export const ENV_PREFIX = "APERTURE_";
export const FILE_SUFFIX = "_FILE";

export interface ConfigKey {
  readonly name: string;
  readonly secret?: boolean;
  readonly public?: boolean;
}

export interface ConfigSchema<T> {
  readonly keys: readonly ConfigKey[];
  readonly defaults: Readonly<Record<string, string>>;
  readonly shape: z.ZodType<T>;
}

export interface ConfigSources {
  readonly argv?: readonly string[];
  readonly env?: Readonly<Record<string, string | undefined>>;
  readonly file?: string;
}

export interface ResolvedConfig<T> {
  readonly config: T;
  readonly publicValues: Readonly<Record<string, string>>;
}

export class ConfigError extends Error {
  override readonly name = "ConfigError";
}

export function envName(key: string): string {
  return ENV_PREFIX + key.replaceAll(".", "_").toUpperCase();
}

export function fileEnvName(key: ConfigKey): string | undefined {
  return key.secret ? envName(key.name) + FILE_SUFFIX : undefined;
}

export function flagName(key: string): string {
  return "--" + key.replaceAll(/[._]/g, "-");
}

export function defineSchema<T>(schema: ConfigSchema<T>): ConfigSchema<T> {
  const byEnv = new Map<string, string[]>();
  for (const key of schema.keys) {
    if (key.secret && key.public) {
      throw new ConfigError(`${key.name} is marked both secret and public`);
    }
    for (const env of [envName(key.name), fileEnvName(key)]) {
      if (env !== undefined) {
        byEnv.set(env, [...(byEnv.get(env) ?? []), key.name]);
      }
    }
  }
  for (const [env, names] of byEnv) {
    if (names.length > 1) {
      throw new ConfigError(`keys ${names.join(", ")} share the environment name ${env}`);
    }
  }
  for (const name of Object.keys(schema.defaults)) {
    if (!schema.keys.some((key) => key.name === name)) {
      throw new ConfigError(`default for unknown configuration key ${name}`);
    }
  }
  return schema;
}

export function loadConfig<T>(
  schema: ConfigSchema<T>,
  sources: ConfigSources = {},
): ResolvedConfig<T> {
  const known = new Map(schema.keys.map((key) => [key.name, key]));
  const values: Record<string, string> = { ...schema.defaults };

  if (sources.file !== undefined && existsSync(sources.file)) {
    for (const [name, value] of Object.entries(readFile(sources.file))) {
      const key = known.get(name);
      if (key === undefined) {
        throw new ConfigError(`unknown configuration key ${name} in file`);
      }
      if (key.secret) {
        throw new ConfigError(
          `${name} is a secret and may only come from the environment, not from the file`,
        );
      }
      values[name] = value;
    }
  }

  const env = sources.env ?? {};
  const byEnv = new Map(schema.keys.map((key) => [envName(key.name), key]));
  const byFileEnv = new Map(schema.keys.map((key) => [fileEnvName(key), key]));
  for (const [name, value] of Object.entries(env)) {
    if (!name.startsWith(ENV_PREFIX) || value === undefined) {
      continue;
    }
    const key = byEnv.get(name);
    if (key !== undefined) {
      values[key.name] = value;
      continue;
    }
    const fileKey = byFileEnv.get(name);
    if (fileKey === undefined) {
      throw new ConfigError(`unknown configuration variable ${name}`);
    }
    if (env[envName(fileKey.name)] !== undefined) {
      throw new ConfigError(`set ${envName(fileKey.name)} or ${name}, not both`);
    }
    values[fileKey.name] = readSecretFile(name, value);
  }

  const byFlag = new Map(schema.keys.map((key) => [flagName(key.name), key]));
  const argv = [...(sources.argv ?? [])];
  for (let arg = argv.shift(); arg !== undefined; arg = argv.shift()) {
    const eq = arg.indexOf("=");
    const flag = eq > 0 ? arg.slice(0, eq) : arg;
    const value = eq > 0 ? arg.slice(eq + 1) : argv.shift();
    if (value === undefined) {
      throw new ConfigError(`flag ${arg} needs a value`);
    }
    const key = byFlag.get(flag);
    if (key === undefined) {
      throw new ConfigError(`unknown flag ${flag}`);
    }
    if (key.secret) {
      throw new ConfigError(
        `${key.name} is a secret and may only come from the environment, not from a flag`,
      );
    }
    values[key.name] = value;
  }

  for (const key of schema.keys) {
    if (!(key.name in values)) {
      throw new ConfigError(`missing configuration key ${key.name} (set ${envName(key.name)})`);
    }
  }

  const parsed = schema.shape.safeParse(nest(values));
  if (!parsed.success) {
    throw new ConfigError(`invalid configuration: ${parsed.error.message}`);
  }

  const publicValues: Record<string, string> = {};
  for (const key of schema.keys) {
    const value = values[key.name];
    if (key.public && value !== undefined) {
      publicValues[key.name] = value;
    }
  }
  return { config: parsed.data, publicValues };
}

function readSecretFile(name: string, path: string): string {
  let content: string;
  try {
    content = readFileSync(path, "utf8");
  } catch (error) {
    throw new ConfigError(`cannot read the file ${path} named by ${name}`, { cause: error });
  }
  return content.replace(/[\r\n]+$/, "");
}

function readFile(path: string): Record<string, string> {
  const root: unknown = parse(readFileSync(path, "utf8"));
  if (root === null || root === undefined) {
    return {};
  }
  if (typeof root !== "object" || Array.isArray(root)) {
    throw new ConfigError(`configuration file ${path} is not a mapping`);
  }
  const out: Record<string, string> = {};
  flatten("", root as Record<string, unknown>, out);
  return out;
}

function flatten(prefix: string, node: Record<string, unknown>, out: Record<string, string>) {
  for (const [name, value] of Object.entries(node)) {
    const path = prefix === "" ? name : `${prefix}.${name}`;
    if (value !== null && typeof value === "object" && !Array.isArray(value)) {
      flatten(path, value as Record<string, unknown>, out);
    } else {
      out[path] = String(value);
    }
  }
}

function nest(values: Record<string, string>): Record<string, unknown> {
  const root: Record<string, unknown> = {};
  for (const [name, value] of Object.entries(values)) {
    const parts = name.split(".");
    const leaf = parts.pop() ?? name;
    let node = root;
    for (const part of parts) {
      node = (node[part] ??= {}) as Record<string, unknown>;
    }
    node[leaf] = value;
  }
  return root;
}
