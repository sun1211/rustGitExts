/** A minimal typed event emitter for host-internal fan-out (no VS Code dependency, so it is unit-testable). */
export type Listener<T> = (value: T) => void;
export type Disposer = () => void;

export class Emitter<T> {
  private readonly listeners = new Set<Listener<T>>();

  subscribe(listener: Listener<T>): Disposer {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  emit(value: T): void {
    // Copy first: a listener may unsubscribe itself while being called
    for (const listener of [...this.listeners]) {
      listener(value);
    }
  }

  get size(): number {
    return this.listeners.size;
  }
}
