import { expect, test } from "@playwright/test";
import { aperture, runningContainers } from "./stack.ts";

test("@AC-1 one command starts the stack", async () => {
  await test.step("Given a clean checkout and no Aperture container running", () => {
    expect(aperture("dev", "down").status).toBe(0);
    expect(runningContainers()).toEqual([]);
  });

  const up = await test.step('When the developer runs "aperture dev up"', () =>
    aperture("dev", "up"));

  await test.step("Then the command exits with status 0", () => {
    expect(up.status, up.output).toBe(0);
  });

  await test.step("And every Aperture container reports healthy", () => {
    const containers = runningContainers();
    expect(containers.length).toBeGreaterThan(0);
    for (const container of containers) {
      expect(container, container.name).toMatchObject({ health: "healthy" });
    }
  });
});
