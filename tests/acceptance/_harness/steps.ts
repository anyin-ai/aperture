import { test } from "@playwright/test";

type Body<T> = () => T | Promise<T>;

function step(keyword: "Given" | "When" | "Then" | "And" | "But") {
  return <T>(text: string, body: Body<T>): Promise<T> =>
    test.step(`${keyword} ${text}`, async () => body());
}

export const given = step("Given");
export const when = step("When");
export const then = step("Then");
export const and = step("And");
export const but = step("But");
