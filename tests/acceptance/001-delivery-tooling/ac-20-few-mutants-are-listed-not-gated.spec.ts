import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, parsed } from "./checkout.ts";

interface Entry {
  readonly check: string;
  readonly survivors?: readonly { readonly file: string; readonly line: number }[];
}

test("@AC-20 few mutants are listed, not gated", async () => {
  const repo = await given(
    'the fixture spec "few-mutants", with four mutants of which two survived',
    () => checkout(["016-few-mutants"]),
  );

  const result = await when(
    'the developer runs "aperture dev verify spec few-mutants --json"',
    () => repo.aperture("dev", "verify", "spec", "few-mutants", "--json"),
  );

  await then("the command exits with status 0", () => {
    expect(result.status, result.output).toBe(0);
  });

  await and("the entry lists the two surviving mutants for the verifier", () => {
    const scorecard = parsed(result.stdout) as { entries: Entry[] } | undefined;
    const mutation = scorecard?.entries.find((entry) => entry.check === "mutation");
    expect(mutation?.survivors?.map((survivor) => [survivor.file, survivor.line])).toEqual([
      ["services/greeter/src/domain/greeting.rs", 4],
      ["services/greeter/src/domain/greeting.rs", 6],
    ]);
  });
});
