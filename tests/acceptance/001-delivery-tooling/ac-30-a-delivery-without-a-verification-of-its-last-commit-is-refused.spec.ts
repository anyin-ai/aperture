import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, TRAILERS } from "./checkout.ts";

test("@AC-30 a delivery without a verification of its last commit is refused", async () => {
  const repo = checkout(["001-good"]);
  const last = await given(
    'a delivery branch whose "verification.md" names a commit before the last implementer commit',
    () => {
      repo.branch("impl/001-good");
      const first = repo.commit(
        "feat: greet by name",
        { Spec: "001", Role: "implementer", ...TRAILERS, Session: "implementer" },
        { "services/greeter/src/domain/greeting.rs": "pub fn greeting() {}\n" },
      );
      repo.commit(
        "docs: verify the greeting",
        { Spec: "001", Role: "verifier", ...TRAILERS, Session: "verifier" },
        {
          "specs/001-good/verification.md": `# Verification\n\nLast implementer commit verified: \`${first.short}\`.\n`,
        },
      );
      return repo.commit(
        "fix: greet politely",
        { Spec: "001", Role: "implementer", ...TRAILERS, Session: "implementer" },
        {
          "services/greeter/src/domain/greeting.rs":
            'pub fn greeting() -> &\'static str { "hello" }\n',
        },
      );
    },
  );

  const result = await when('the developer runs "aperture dev role check"', () =>
    repo.aperture("dev", "role", "check"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the last implementer commit as unverified", () => {
    expect(result.output).toContain(`last implementer commit ${last.short} is unverified`);
  });
});
