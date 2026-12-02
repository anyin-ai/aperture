import { expect, test, type APIResponse } from "@playwright/test";
import { aperture } from "./stack.ts";

test("@AC-3 the API answers through the edge", async ({ request }) => {
  await test.step("Given the stack is running", () => {
    const up = aperture("dev", "up");
    expect(up.status, up.output).toBe(0);
  });

  const response: APIResponse =
    await test.step('When the developer requests "GET http://localhost:8080/api/v1/health"', () =>
      request.get("http://localhost:8080/api/v1/health"));

  await test.step("Then the response status is 200", () => {
    expect(response.status()).toBe(200);
  });

  await test.step('And the response body has "status" equal to "ok"', async () => {
    expect(await response.json()).toMatchObject({ status: "ok" });
  });
});
