import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { isAbsolute, join, resolve } from "node:path";
import { test } from "@playwright/test";

export const REPOSITORY = resolve(import.meta.dirname, "../../..");

const DEFAULT_TIMEOUT_MS = 20 * 60 * 1000;
const testStartTimes = new WeakMap<object, number>();

export interface Run {
  readonly status: number | null;
  readonly stdout: string;
  readonly stderr: string;
  readonly output: string;
}

export interface RunOptions {
  readonly cwd?: string;
  readonly env?: Readonly<Record<string, string>>;
  readonly timeout?: number;
}

export function apertureBinary(): string {
  const chosen = process.env["ACCEPTANCE_APERTURE"];
  if (chosen) {
    return isAbsolute(chosen) ? chosen : resolve(REPOSITORY, chosen);
  }
  const launcher = resolve(REPOSITORY, "aperture");
  return existsSync(launcher) ? launcher : "aperture";
}

function proofIsolationEnv(): Record<string, string> {
  const env: Record<string, string> = {};
  const project = process.env["ACCEPTANCE_COMPOSE_PROJECT"];
  if (project) {
    env["COMPOSE_PROJECT_NAME"] = project;
  }
  const edgePort = process.env["ACCEPTANCE_EDGE_PORT"];
  if (edgePort) {
    env["APERTURE_EDGE_PORT"] = edgePort;
  }
  return env;
}

function commandTimeoutMs(requested?: number): number {
  if (requested !== undefined && Number.isFinite(requested) && requested > 0) {
    return requested;
  }
  try {
    const info = test.info();
    if (info.timeout > 0) {
      let startedAt = testStartTimes.get(info);
      if (startedAt === undefined) {
        startedAt = Date.now();
        testStartTimes.set(info, startedAt);
      }
      return Math.max(1, info.timeout - (Date.now() - startedAt));
    }
  } catch {
    return DEFAULT_TIMEOUT_MS;
  }
  return DEFAULT_TIMEOUT_MS;
}

export function run(command: string, args: readonly string[], options: RunOptions = {}): Run {
  const overridesDockerHost =
    options.env !== undefined && Object.hasOwn(options.env, "DOCKER_HOST");
  const inherited = Object.entries(process.env).filter(
    (entry): entry is [string, string] =>
      !entry[0].startsWith("APERTURE_") &&
      !(overridesDockerHost && entry[0] === "DOCKER_CONTEXT") &&
      entry[1] !== undefined,
  );
  const result = spawnSync(command, args, {
    cwd: options.cwd ?? REPOSITORY,
    env: { ...Object.fromEntries(inherited), ...options.env, ...proofIsolationEnv() },
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    timeout: commandTimeoutMs(options.timeout),
    killSignal: "SIGKILL",
  });
  if (result.error) {
    throw result.error;
  }
  return {
    status: result.status,
    stdout: result.stdout,
    stderr: result.stderr,
    output: `${result.stdout}${result.stderr}`,
  };
}

function defaultApertureCwd(): string {
  const chosen = process.env["ACCEPTANCE_APERTURE_CWD"];
  if (chosen) {
    return isAbsolute(chosen) ? chosen : resolve(REPOSITORY, chosen);
  }
  return REPOSITORY;
}

export function aperture(args: readonly string[], options: RunOptions = {}): Run {
  const cwd = options.cwd ?? defaultApertureCwd();
  if (options.env?.["XDG_CONFIG_HOME"] !== undefined) {
    return run(apertureBinary(), args, { ...options, cwd });
  }
  const configHome = mkdtempSync(join(tmpdir(), "aperture-cli-config-"));
  try {
    return run(apertureBinary(), args, {
      ...options,
      cwd,
      env: { ...options.env, XDG_CONFIG_HOME: configHome },
    });
  } finally {
    rmSync(configHome, { recursive: true, force: true });
  }
}
