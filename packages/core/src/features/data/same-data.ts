/**
 * Structural equality of plain data: what answers are made of once they crossed a process boundary
 * (primitives, arrays and records; no class instances, no cycles). Moved here unchanged from
 * `RevisionService` (docs/plan/04-performance R2-06) so the hooks can keep the previous answer when a reload
 * returns the same thing: every `useMemo` and `memo` downstream then sees the same reference and does nothing.
 *
 * The cost is O(size of the data); it stops at the first difference.
 */
export function isSameData(a: unknown, b: unknown): boolean {
  if (a === b) {
    return true;
  }
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) {
    return false;
  }
  if (Array.isArray(a) || Array.isArray(b)) {
    return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((item, index) => isSameData(item, b[index]));
  }
  const recordA = a as Readonly<Record<string, unknown>>;
  const recordB = b as Readonly<Record<string, unknown>>;
  const keys = Object.keys(recordA);
  return keys.length === Object.keys(recordB).length && keys.every((key) => isSameData(recordA[key], recordB[key]));
}
