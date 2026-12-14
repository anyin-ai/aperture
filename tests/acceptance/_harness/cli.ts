import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { isAbsolute, resolve } from "node:path";

export const REPOSITORY = resolve(import.meta.dirname, "../../..");

export interface Run {
  readonly status: number | null;
  readonly stdout: string;
  readonly stderr: string;
  readonly output: string;
}

export interface RunOptions {
  readonly cwd?: string;
  readonly env?: Readonly<Record<string, string>>;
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

export function run(command: string, args: readonly string[], options: RunOptions = {}): Run {
  const inherited = Object.entries(process.env).filter(
    (entry): entry is [string, string] =>
      !entry[0].startsWith("APERTURE_") && entry[1] !== undefined,
  );
  const result = spawnSync(command, args, {
    cwd: options.cwd ?? REPOSITORY,
    env: { ...Object.fromEntries(inherited), ...options.env, ...proofIsolationEnv() },
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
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
  return run(apertureBinary(), args, {
    ...options,
    cwd: options.cwd ?? defaultApertureCwd(),
  });
}
