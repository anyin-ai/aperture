import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";

export type State = "approved" | "tested" | "delivered";

export interface SpecFolder {
  readonly name: string;
  readonly state: State;
}

interface Lock {
  readonly retires?: readonly { readonly file: string }[];
}

const SPEC_NAME = /^\d{3}-[a-z0-9-]+$/;

export function specs(repository: string): SpecFolder[] {
  const dir = join(repository, "specs");
  if (!existsSync(dir)) {
    return [];
  }
  return readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory() && SPEC_NAME.test(entry.name))
    .map((entry) => {
      const has = (file: string) => existsSync(join(dir, entry.name, file));
      const state: State = has("verification.md")
        ? "delivered"
        : has("acceptance.lock")
          ? "tested"
          : "approved";
      return { name: entry.name, state };
    })
    .sort((a, b) => a.name.localeCompare(b.name));
}

export function retired(repository: string): string[] {
  const acceptance = join(repository, "tests", "acceptance");
  return specs(repository)
    .filter((spec) => spec.state === "delivered")
    .flatMap((spec) => {
      const path = join(repository, "specs", spec.name, "acceptance.lock");
      if (!existsSync(path)) {
        return [];
      }
      const lock = JSON.parse(readFileSync(path, "utf8")) as Lock;
      return (lock.retires ?? []).map((entry) =>
        relative(acceptance, join(repository, entry.file)),
      );
    });
}

export interface Project {
  readonly name: string;
  readonly testMatch: string[];
  readonly testIgnore: string[];
}

const FIXTURES = "**/fixtures/**";

export function projects(repository: string, only?: string): Project[] {
  if (only) {
    return [{ name: only, testMatch: [`${only}/**/*.spec.ts`], testIgnore: [FIXTURES] }];
  }
  const all = specs(repository);
  const matching = (state: State) =>
    all.filter((spec) => spec.state === state).map((spec) => `${spec.name}/**/*.spec.ts`);
  return [
    {
      name: "required",
      testMatch: matching("delivered"),
      testIgnore: [FIXTURES, ...retired(repository)],
    },
    { name: "pending", testMatch: matching("tested"), testIgnore: [FIXTURES] },
  ];
}
