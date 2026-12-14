import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, packetSections } from "./checkout.ts";

test("@AC-21 the packet has the eight sections in order", async () => {
  const repo = await given(
    'the fixture spec "good" with "verification.json" and "verification.md"',
    () => {
      const created = checkout(["001-good"]);
      expect(created.exists("specs/001-good/verification.json")).toBe(true);
      expect(created.exists("specs/001-good/verification.md")).toBe(true);
      return created;
    },
  );

  const result = await when('the developer runs "aperture dev verify spec good --packet"', () =>
    repo.aperture("dev", "verify", "spec", "good", "--packet"),
  );

  await then(
    'the output has the eight review-packet sections in the order "AGENTS.md" gives',
    () => {
      const expected = packetSections(repo.read("AGENTS.md"));
      expect(expected).toHaveLength(8);
      const headings = [...result.stdout.matchAll(/^## \d+\. (.+)$/gm)].map((match) => match[1]);
      expect(headings, result.output).toEqual(expected);
    },
  );

  await and('the section "Not verified" says "none"', () => {
    const section = /^## \d+\. Not verified\n([\s\S]*?)(?=^## |(?![\s\S]))/m.exec(result.stdout);
    expect(section?.[1]?.trim(), result.output).toBe("none");
  });
});
