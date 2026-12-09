import { connection } from "next/server";
import { z } from "zod";
import { loadWebConfig } from "../config.ts";

const Health = z.object({ status: z.enum(["ok", "unavailable"]) });

type Status = z.infer<typeof Health>["status"] | "unreachable";

async function fetchStatus(edgeUrl: string): Promise<Status> {
  try {
    const response = await fetch(new URL("/api/v1/health", edgeUrl), { cache: "no-store" });
    const parsed = Health.safeParse(await response.json());
    return parsed.success ? parsed.data.status : "unreachable";
  } catch {
    return "unreachable";
  }
}

export async function CoreApiStatus() {
  await connection();
  const { config } = loadWebConfig(process.env);
  const status = await fetchStatus(config.edge.url);
  return <p role="status">core-api: {status}</p>;
}
