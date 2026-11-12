/**
 * Holds back the events a Browse panel nobody can see would otherwise react to. The panel is created with
 * `retainContextWhenHidden`, so its page stays alive in a background tab and keeps working: on every
 * `repoChanged` it would fetch revisions, changes and branches from the host, which starts git processes
 * and React work for a panel no one is looking at. While the panel is hidden the gate keeps one merged
 * event instead, and `flush` delivers it when the tab is shown again. Pure (no VS Code import), so it is
 * unit-testable.
 */
import { HOST_EVENTS, type RepoChangedPayload } from "../../shared/service-contract.js";

/** A host-side event the panel forwards to the webview. */
export interface HostEvent {
  readonly name: (typeof HOST_EVENTS)[keyof typeof HOST_EVENTS];
  readonly payload: unknown;
}

export interface EventGate {
  /** Delivers `event` now, or holds it while the panel is hidden. */
  offer(event: HostEvent): void;
  /** Delivers what was held (the panel became visible): the merged `repoChanged`, then the latest `stateChanged`. */
  flush(): void;
}

export function createEventGate(isVisible: () => boolean, deliver: (event: HostEvent) => void): EventGate {
  let heldRepoChanged: RepoChangedPayload | undefined;
  let heldState: HostEvent | undefined;
  return {
    offer(event) {
      // A visible panel gets everything at once. A browse request is the user asking for something now (the
      // host reveals the panel for it), so it is never held either
      if (isVisible() || event.name === HOST_EVENTS.browseRequest) {
        deliver(event);
        return;
      }
      if (event.name === HOST_EVENTS.repoChanged) {
        const incoming = event.payload as RepoChangedPayload;
        // One refetch covers every change that happened meanwhile, and it must reload history if any of them moved it
        heldRepoChanged = { historyChanged: (heldRepoChanged?.historyChanged ?? false) || incoming.historyChanged };
        return;
      }
      if (event.name === HOST_EVENTS.stateChanged) {
        // Only the newest state matters: it replaces the older ones
        heldState = event;
        return;
      }
      // An event kind this gate does not know is passed on rather than silently lost
      deliver(event);
    },
    flush() {
      const repoChanged = heldRepoChanged;
      const state = heldState;
      heldRepoChanged = undefined;
      heldState = undefined;
      if (repoChanged !== undefined) {
        deliver({ name: HOST_EVENTS.repoChanged, payload: repoChanged });
      }
      if (state !== undefined) {
        deliver(state);
      }
    },
  };
}
