import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, parsed } from "./checkout.ts";

const GOOD_TEST = "tests/acceptance/001-good/ac-1-greeting-prints-hello.spec.ts";

interface Entry {
  readonly check: string;
  readonly status: string;
  readonly evidence: readonly string[];
}

test("@AC-22 a new skip marker is flagged", async () => {
  const repo = checkout(["001-good"]);
  const line = await given("a branch that adds a skip marker to a test", () => {
    repo.branch("impl/001-good");
    const marker = ["test", "skip"].join(".");
    const original = repo.read(GOOD_TEST);
    const changed = original.replace('test("@AC-1', `${marker}("@AC-1`);
    expect(changed).not.toBe(original);
    repo.commit("test: pause the greeting test", {}, { [GOOD_TEST]: changed });
    return changed.split("\n").findIndex((text) => text.includes(marker)) + 1;
  });

  const result = await when('the developer runs "aperture dev verify spec good --json"', () =>
    repo.aperture("dev", "verify", "spec", "good", "--json"),
  );

  const scorecard = parsed(result.stdout) as { entries: Entry[] } | undefined;
  await then("the anti-cheat entry fails", () => {
    const entry = scorecard?.entries.find((candidate) => candidate.check === "anti-cheat");
    expect(entry?.status, result.output).toBe("fail");
  });

  await and("its evidence names the file and the line", () => {
    const entry = scorecard?.entries.find((candidate) => candidate.check === "anti-cheat");
    expect(entry?.evidence.join("\n")).toContain(`${GOOD_TEST}:${line}`);
  });
});
