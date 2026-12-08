import { expect, test } from "@playwright/test";
import { aperture } from "./stack.ts";

const SERVICES = ["postgres", "traefik", "core-api", "web"];

test("@AC-4 status lists every container", async () => {
  await test.step("Given the stack is running", () => {
    const up = aperture("dev", "up");
    expect(up.status, up.output).toBe(0);
  });

  const status = await test.step('When the developer runs "aperture dev status"', () =>
    aperture("dev", "status"));
  const lines = status.output.split("\n").map((line) => line.trim().split(/\s+/));

  await test.step('Then the output lists "postgres", "traefik", "core-api" and "web"', () => {
    for (const service of SERVICES) {
      expect(
        lines.some(([name]) => name === service),
        `${service} in:\n${status.output}`,
      ).toBe(true);
    }
  });

  await test.step('And each is shown as "healthy"', () => {
    for (const service of SERVICES) {
      expect(lines.find(([name]) => name === service)?.slice(1), status.output).toEqual([
        "healthy",
      ]);
    }
  });
});
