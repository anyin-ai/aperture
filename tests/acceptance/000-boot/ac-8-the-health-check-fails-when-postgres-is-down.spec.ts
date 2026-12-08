import { expect, test, type APIResponse } from "@playwright/test";
import { aperture, stopContainer } from "./stack.ts";

test("@AC-8 the health check fails when Postgres is down", async ({ request }) => {
  await test.step("Given the stack is running", () => {
    const up = aperture("dev", "up");
    expect(up.status, up.output).toBe(0);
  });

  try {
    await test.step('And the "postgres" container has been stopped', () => {
      const stop = stopContainer("postgres");
      expect(stop.status, stop.output).toBe(0);
    });

    const response: APIResponse =
      await test.step('When the developer requests "GET http://localhost:8080/api/v1/health"', () =>
        request.get("http://localhost:8080/api/v1/health"));

    await test.step("Then the response status is 503", () => {
      expect(response.status()).toBe(503);
    });

    await test.step('And the response body has "status" equal to "unavailable"', async () => {
      expect(await response.json()).toMatchObject({ status: "unavailable" });
    });
  } finally {
    aperture("dev", "up");
  }
});
