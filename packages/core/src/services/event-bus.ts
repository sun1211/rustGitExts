/** A tiny typed pub-sub used by every service's `on<Event>()` API (convention §5.1). No external dependency. */

export type Unsubscribe = () => void;

export class EventBus<T> {
  private readonly listeners = new Set<(payload: T) => void>();

  subscribe(listener: (payload: T) => void): Unsubscribe {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  emit(payload: T): void {
    for (const listener of this.listeners) {
      listener(payload);
    }
  }
}
