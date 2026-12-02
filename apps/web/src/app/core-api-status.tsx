"use client";

import { useEffect, useState } from "react";
import { z } from "zod";

const Health = z.object({ status: z.enum(["ok", "unavailable"]) });

type Status = z.infer<typeof Health>["status"] | "checking" | "unreachable";

export function CoreApiStatus() {
  const [status, setStatus] = useState<Status>("checking");

  useEffect(() => {
    const controller = new AbortController();
    fetch("/api/v1/health", { cache: "no-store", signal: controller.signal })
      .then((response) => response.json())
      .then((body: unknown) => {
        const parsed = Health.safeParse(body);
        setStatus(parsed.success ? parsed.data.status : "unreachable");
      })
      .catch(() => {
        if (!controller.signal.aborted) {
          setStatus("unreachable");
        }
      });
    return () => controller.abort();
  }, []);

  return <p role="status">core-api: {status}</p>;
}
