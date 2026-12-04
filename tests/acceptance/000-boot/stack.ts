import { spawnSync } from "node:child_process";
import { resolve } from "node:path";

export const REPOSITORY = resolve(import.meta.dirname, "../../..");

export interface Run {
  readonly status: number | null;
  readonly output: string;
}

function run(command: string, args: readonly string[]): Run {
  const env = Object.fromEntries(
    Object.entries(process.env).filter(([name]) => !name.startsWith("APERTURE_")),
  );
  const result = spawnSync(command, args, {
    cwd: REPOSITORY,
    env,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.error) {
    throw result.error;
  }
  return { status: result.status, output: `${result.stdout}${result.stderr}` };
}

export function aperture(...args: string[]): Run {
  return run(resolve(REPOSITORY, "aperture"), args);
}

export interface Container {
  readonly name: string;
  readonly service: string;
  readonly health: string;
}

export function runningContainers(): Container[] {
  const ids = run("docker", [
    "ps",
    "--quiet",
    "--filter",
    "label=com.docker.compose.project=aperture",
  ])
    .output.split(/\s+/)
    .filter(Boolean);
  if (ids.length === 0) {
    return [];
  }
  const inspected = run("docker", [
    "inspect",
    "--format",
    '{{.Name}}\t{{index .Config.Labels "com.docker.compose.service"}}\t{{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}',
    ...ids,
  ]);
  return inspected.output
    .split("\n")
    .filter(Boolean)
    .map((line) => {
      const [name = "", service = "", health = ""] = line.split("\t");
      return { name: name.replace(/^\//, ""), service, health };
    });
}

export function stopContainer(service: string): Run {
  const ids = run("docker", [
    "ps",
    "--quiet",
    "--filter",
    "label=com.docker.compose.project=aperture",
    "--filter",
    `label=com.docker.compose.service=${service}`,
  ])
    .output.split(/\s+/)
    .filter(Boolean);
  return run("docker", ["stop", ...ids]);
}
