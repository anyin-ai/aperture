import { expect, test } from "@playwright/test";
import { aperture } from "./stack.ts";

test("@AC-2 the web app shows that core-api is reachable", async ({ page }) => {
  await test.step("Given the stack is running", () => {
    const up = aperture("dev", "up");
    expect(up.status, up.output).toBe(0);
  });

  await test.step('When the developer opens "http://localhost:8080/"', async () => {
    await page.goto("http://localhost:8080/");
  });

  await test.step('Then the page shows "Aperture"', async () => {
    await expect(page.locator("body")).toContainText("Aperture");
  });

  await test.step('And the page shows "core-api: ok"', async () => {
    await expect(page.locator("body")).toContainText("core-api: ok");
  });
});
