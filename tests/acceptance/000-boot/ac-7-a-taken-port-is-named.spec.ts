import { createServer, type Server } from "node:net";
import { expect, test } from "@playwright/test";
import { aperture, runningContainers } from "./stack.ts";

function listen(port: number): Promise<Server> {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(port, "0.0.0.0", () => resolve(server));
  });
}

test("@AC-7 a taken port is named", async () => {
  const server = await test.step("Given another process listens on port 8080", () => {
    expect(aperture("dev", "down").status).toBe(0);
    expect(runningContainers()).toEqual([]);
    return listen(8080);
  });
  try {
    const up = await test.step('When the developer runs "aperture dev up"', () =>
      aperture("dev", "up"));

    await test.step("Then the command exits with a non-zero status", () => {
      expect(up.status, up.output).not.toBe(0);
      expect(up.status, up.output).not.toBeNull();
    });

    await test.step("And the output names port 8080", () => {
      expect(up.output).toMatch(/\bport 8080\b/);
    });

    await test.step('And the output says another port can be chosen with "--edge-port" or "APERTURE_EDGE_PORT"', () => {
      expect(up.output).toContain("--edge-port");
      expect(up.output).toContain("APERTURE_EDGE_PORT");
    });
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
});
