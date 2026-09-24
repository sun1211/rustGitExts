import { describe, expect, it } from "vitest";
import { createInProcessTransportPair } from "../src/in-process.js";
import { serveServices, publishEvent } from "../src/host.js";
import { createRemoteServices, subscribeToEvents } from "../src/client.js";

interface DemoServices {
  add(a: number, b: number): Promise<number>;
  fail(): Promise<never>;
}

describe("protocol client/host over an in-process transport", () => {
  it("calls a method and resolves with its result", async () => {
    const [hostTransport, clientTransport] = createInProcessTransportPair();
    serveServices({ add: async (...args: readonly unknown[]) => (args[0] as number) + (args[1] as number) }, hostTransport);
    const client = createRemoteServices<DemoServices>(clientTransport);

    await expect(client.add(2, 3)).resolves.toBe(5);
  });

  it("rejects the caller when the method throws", async () => {
    const [hostTransport, clientTransport] = createInProcessTransportPair();
    serveServices(
      {
        fail: async () => {
          throw new Error("boom");
        },
      },
      hostTransport,
    );
    const client = createRemoteServices<DemoServices>(clientTransport);
    await expect(client.fail()).rejects.toThrow("boom");
  });

  it("rejects a call to an unknown method", async () => {
    const [hostTransport, clientTransport] = createInProcessTransportPair();
    serveServices({}, hostTransport);
    const client = createRemoteServices<DemoServices>(clientTransport);
    await expect(client.add(1, 2)).rejects.toThrow(/Unknown method/);
  });

  it("delivers pushed events to subscribers", async () => {
    const [hostTransport, clientTransport] = createInProcessTransportPair();
    const received: unknown[] = [];
    subscribeToEvents(clientTransport, (name, payload) => received.push({ name, payload }));

    publishEvent(hostTransport, "repoChanged", { repoId: "/repo" });
    await new Promise((resolve) => queueMicrotask(() => queueMicrotask(resolve)));

    expect(received).toEqual([{ name: "repoChanged", payload: { repoId: "/repo" } }]);
  });

  it("two independent calls resolve to their own results, not mixed up", async () => {
    const [hostTransport, clientTransport] = createInProcessTransportPair();
    serveServices({ add: async (...args: readonly unknown[]) => (args[0] as number) + (args[1] as number) }, hostTransport);
    const client = createRemoteServices<DemoServices>(clientTransport);

    const [a, b] = await Promise.all([client.add(1, 1), client.add(10, 10)]);
    expect(a).toBe(2);
    expect(b).toBe(20);
  });
});
