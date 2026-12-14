import { expect, test } from "@playwright/test";
import { and, aperture, given, run, then, when } from "../_harness/index.ts";

test("@AC-23 doctor names what is missing", async () => {
  const env = { DOCKER_HOST: "unix:///nonexistent/aperture-doctor.sock" };
  await given("Docker is not running", () => {
    const docker = (() => {
      try {
        return run("docker", ["info"], { env });
      } catch {
        return undefined;
      }
    })();
    expect(docker?.status ?? 1).not.toBe(0);
  });

  const result = await when('the developer runs "aperture dev doctor"', () =>
    aperture(["dev", "doctor"], { env }),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names Docker and how to fix it", () => {
    expect(result.output).toMatch(/Docker: /);
    expect(result.output).toMatch(/Fix: start Docker/);
  });
});
