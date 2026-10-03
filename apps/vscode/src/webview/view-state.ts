/** Per-panel view state kept by VS Code (`getState/setState`): selection, filter, layout (V3-10). */
import { useCallback, useEffect, useRef, useState } from "react";
import { useRuntime } from "./runtime.js";

export type FilesMode = "list" | "tree";

export interface ViewState {
  readonly selectedId: string | undefined;
  readonly filterText: string;
  readonly allBranches: boolean;
  readonly firstParentOnly: boolean;
  readonly hideMerges: boolean;
  readonly detailsOpen: boolean;
  readonly detailsHeight: number;
  readonly filesMode: FilesMode;
}

export const DEFAULT_VIEW_STATE: ViewState = {
  selectedId: undefined,
  filterText: "",
  allBranches: false,
  firstParentOnly: false,
  hideMerges: false,
  detailsOpen: true,
  detailsHeight: 300,
  filesMode: "list",
};

export const MIN_DETAILS_HEIGHT = 140;

/** Merges whatever was saved with the defaults, ignoring fields of the wrong type (an older version's state). */
export function parseViewState(saved: unknown): ViewState {
  if (typeof saved !== "object" || saved === null) {
    return DEFAULT_VIEW_STATE;
  }
  const record = saved as Record<string, unknown>;
  const text = (key: string, fallback: string): string =>
    typeof record[key] === "string" ? (record[key] as string) : fallback;
  const flag = (key: string, fallback: boolean): boolean =>
    typeof record[key] === "boolean" ? (record[key] as boolean) : fallback;
  const height =
    typeof record["detailsHeight"] === "number"
      ? Math.max(MIN_DETAILS_HEIGHT, record["detailsHeight"])
      : DEFAULT_VIEW_STATE.detailsHeight;
  return {
    selectedId: typeof record["selectedId"] === "string" ? record["selectedId"] : undefined,
    filterText: text("filterText", ""),
    allBranches: flag("allBranches", false),
    firstParentOnly: flag("firstParentOnly", false),
    hideMerges: flag("hideMerges", false),
    detailsOpen: flag("detailsOpen", true),
    detailsHeight: height,
    filesMode: record["filesMode"] === "tree" ? "tree" : "list",
  };
}

export function useViewState(): readonly [ViewState, (patch: Partial<ViewState>) => void] {
  const { store } = useRuntime();
  const [state, setState] = useState<ViewState>(() => parseViewState(store.get()));
  const latest = useRef(state);
  latest.current = state;
  useEffect(() => {
    store.set(state);
  }, [store, state]);
  const update = useCallback((patch: Partial<ViewState>) => {
    setState((previous) => ({ ...previous, ...patch }));
  }, []);
  return [state, update];
}
