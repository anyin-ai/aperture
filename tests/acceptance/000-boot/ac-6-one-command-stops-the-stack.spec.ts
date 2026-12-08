import { expect, test } from "@playwright/test";
import { aperture, runningContainers } from "./stack.ts";

test("@AC-6 one command stops the stack", async () => {
  await test.step("Given the stack is running", () => {
    const up = aperture("dev", "up");
    expect(up.status, up.output).toBe(0);
    expect(runningContainers().length).toBeGreaterThan(0);
  });

  const down = await test.step('When the developer runs "aperture dev down"', () =>
    aperture("dev", "down"));

  await test.step("Then the command exits with status 0", () => {
    expect(down.status, down.output).toBe(0);
  });

  await test.step("And no Aperture container is running", () => {
    expect(runningContainers()).toEqual([]);
  });
});
