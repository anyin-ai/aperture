import { expect, test } from "@playwright/test";
import { aperture } from "./stack.ts";

test("@AC-5 logs show one service", async () => {
  await test.step("Given the stack is running", () => {
    const up = aperture("dev", "up");
    expect(up.status, up.output).toBe(0);
  });

  const logs = await test.step('When the developer runs "aperture dev logs core-api"', () =>
    aperture("dev", "logs", "core-api"));
  const lines = logs.output.split("\n").filter(Boolean);

  await test.step('Then the output contains log lines from "core-api"', () => {
    expect(lines.filter((line) => /^core-api[-\w]*\s+\|/.test(line)).length).toBeGreaterThan(0);
  });

  await test.step('And the output contains no log line from "web"', () => {
    expect(lines.filter((line) => /^web[-\w]*\s+\|/.test(line))).toEqual([]);
  });
});
