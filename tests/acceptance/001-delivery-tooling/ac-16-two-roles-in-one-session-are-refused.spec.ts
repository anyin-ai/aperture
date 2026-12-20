import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, TRAILERS } from "./checkout.ts";

test("@AC-16 two roles in one session are refused", async () => {
  const repo = checkout(["001-good"]);
  const [implementer, verifier] = await given(
    'a branch where an implementer commit and a verifier commit carry the same "Session" trailer',
    () => {
      repo.branch("impl/001-good");
      const first = repo.commit(
        "feat: greet by name",
        { Spec: "001", Role: "implementer", ...TRAILERS, Session: "shared-session" },
        { "services/greeter/src/domain/greeting.rs": "pub fn greeting() {}\n" },
      );
      const second = repo.commit(
        "docs: verify the greeting",
        { Spec: "001", Role: "verifier", ...TRAILERS, Session: "shared-session" },
        {
          "specs/001-good/verification.md": `# Verification\n\nLast implementer commit verified: \`${first.short}\`.\n`,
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

  await and("the output names both commits and the shared session", () => {
    const line = result.output.split("\n").find((text) => text.includes("shared-session")) ?? "";
    expect(line, result.output).toContain(implementer.short);
    expect(line).toContain(verifier.short);
  });
});
