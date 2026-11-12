import { describe, expect, it } from "vitest";
import { createEventGate, type HostEvent } from "../../src/host/webviews/event-gate.js";
import { HOST_EVENTS } from "../../src/shared/service-contract.js";

function setup(): { delivered: HostEvent[]; setVisible: (visible: boolean) => void; gate: ReturnType<typeof createEventGate> } {
  const delivered: HostEvent[] = [];
  let visible = true;
  const gate = createEventGate(
    () => visible,
    (event) => void delivered.push(event),
  );
  return { delivered, setVisible: (value) => void (visible = value), gate };
}

const repoChanged = (historyChanged: boolean): HostEvent => ({ name: HOST_EVENTS.repoChanged, payload: { historyChanged } });
const stateChanged = (branch: string): HostEvent => ({ name: HOST_EVENTS.stateChanged, payload: { branch } });

describe("createEventGate", () => {
  it("passes everything straight through while the panel is visible", () => {
    const { delivered, gate } = setup();
    gate.offer(repoChanged(false));
    gate.offer(stateChanged("main"));
    gate.offer({ name: HOST_EVENTS.browseRequest, payload: { kind: "find" } });
    expect(delivered.map((event) => event.name)).toEqual([HOST_EVENTS.repoChanged, HOST_EVENTS.stateChanged, HOST_EVENTS.browseRequest]);
  });

  it("holds repoChanged while hidden and delivers one merged event on flush, keeping historyChanged if any held one had it", () => {
    const { delivered, setVisible, gate } = setup();
    setVisible(false);
    gate.offer(repoChanged(false));
    gate.offer(repoChanged(true));
    gate.offer(repoChanged(false));
    expect(delivered).toEqual([]);
    gate.flush();
    expect(delivered).toEqual([repoChanged(true)]);
  });

  it("merges to historyChanged false when none of the held changes touched history", () => {
    const { delivered, setVisible, gate } = setup();
    setVisible(false);
    gate.offer(repoChanged(false));
    gate.offer(repoChanged(false));
    gate.flush();
    expect(delivered).toEqual([repoChanged(false)]);
  });

  it("keeps only the latest stateChanged", () => {
    const { delivered, setVisible, gate } = setup();
    setVisible(false);
    gate.offer(stateChanged("one"));
    gate.offer(stateChanged("two"));
    gate.offer(stateChanged("three"));
    gate.flush();
    expect(delivered).toEqual([stateChanged("three")]);
  });

  it("delivers a browseRequest at once even while hidden (the user asked for it)", () => {
    const { delivered, setVisible, gate } = setup();
    setVisible(false);
    const request: HostEvent = { name: HOST_EVENTS.browseRequest, payload: { kind: "reveal", id: "abc" } };
    gate.offer(request);
    expect(delivered).toEqual([request]);
  });

  it("delivers the merged repoChanged before the latest state, and nothing twice", () => {
    const { delivered, setVisible, gate } = setup();
    setVisible(false);
    gate.offer(stateChanged("a"));
    gate.offer(repoChanged(true));
    gate.flush();
    expect(delivered.map((event) => event.name)).toEqual([HOST_EVENTS.repoChanged, HOST_EVENTS.stateChanged]);
    // A second flush has nothing left to deliver
    gate.flush();
    expect(delivered).toHaveLength(2);
  });

  it("starts a new hold after a flush", () => {
    const { delivered, setVisible, gate } = setup();
    setVisible(false);
    gate.offer(repoChanged(true));
    gate.flush();
    gate.offer(repoChanged(false));
    gate.flush();
    expect(delivered).toEqual([repoChanged(true), repoChanged(false)]);
  });

  it("flush with nothing held delivers nothing", () => {
    const { delivered, gate } = setup();
    gate.flush();
    expect(delivered).toEqual([]);
  });

  it("passes an event kind it does not know instead of losing it", () => {
    const { delivered, setVisible, gate } = setup();
    setVisible(false);
    const unknown = { name: "somethingNew", payload: 1 } as unknown as HostEvent;
    gate.offer(unknown);
    expect(delivered).toEqual([unknown]);
  });
});
