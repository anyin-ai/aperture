import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, TRAILERS } from "./checkout.ts";

test("@AC-17 a Tier 2 verifier on the implementer's model family is refused", async () => {
  const repo = checkout(["015-low-mutation"]);
  const [implementer, verifier] = await given(
    "a Tier 2 fixture spec whose implementer and verifier commits name models of one family",
    () => {
      expect(repo.read("specs/015-low-mutation/spec.md")).toContain("Tier 2.");
      const roles = repo.read("quality/roles.yaml");
      const modelFamilies = /^model_families:[^\n]*(?:\n(?:[ \t]+[^\n]*|[ \t]*(?=\n[ \t]+)))*/m;
      expect(roles).toMatch(modelFamilies);
      repo.commit(
        "chore: name the fixture model family",
        { Role: "maintainer" },
        {
          "quality/roles.yaml": roles.replace(
            modelFamilies,
            'model_families:\n  fixture-family:\n    - "fixture-large-*"\n    - "fixture-small-*"',
          ),
        },
      );
      repo.branch("impl/015-low-mutation");
      const first = repo.commit(
        "feat: greet by name",
        { Spec: "015", Role: "implementer", ...TRAILERS, Session: "one", Model: "fixture-large-2" },
        { "services/greeter/src/domain/greeting.rs": "pub fn greeting() {}\n" },
      );
      const second = repo.commit(
        "docs: verify the greeting",
        { Spec: "015", Role: "verifier", ...TRAILERS, Session: "two", Model: "fixture-small-1" },
        {
          "specs/015-low-mutation/verification.md": `# Verification\n\nLast implementer commit verified: \`${first.short}\`.\n`,
        },
      );
      return [first, second] as const;
    },
  );

  const result = await when('the developer runs "aperture dev role check"', () =>
    repo.aperture("dev", "role", "check"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the family and both commits", () => {
    const line = result.output.split("\n").find((text) => text.includes("fixture-family")) ?? "";
    expect(line, result.output).toContain(implementer.short);
    expect(line).toContain(verifier.short);
  });
});
