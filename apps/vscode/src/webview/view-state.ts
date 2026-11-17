/** Per-panel view state kept by VS Code (`getState/setState`): selection, filter, layout (V3-10). */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  DEFAULT_REVISION_FILTER,
  type AdvancedFilterModel,
  type BranchScope,
  type RevisionFilterModel,
  type TextFilterKind,
} from "../shared/service-contract.js";
import { useRuntime } from "./runtime.js";

export type FilesMode = "list" | "tree";

/** Columns of the grid after the graph and message, as the desktop (`Author`, `Date`, `ID`). */
export type ColumnId = "author" | "date" | "id";

export interface ColumnLayout {
  readonly widths: Readonly<Record<ColumnId, number>>;
  readonly hidden: readonly ColumnId[];
}

/** The desktop's mac column widths (Author 110 plus the avatar, Date 100, ID 70). */
export const DEFAULT_COLUMNS: ColumnLayout = { widths: { author: 128, date: 100, id: 70 }, hidden: [] };

export const MIN_COLUMN_WIDTH = 40;

export interface ViewState {
  /** The selected rows, primary (the one the details show) first. */
  readonly selectedIds: readonly string[];
  readonly filter: RevisionFilterModel;
  readonly detailsOpen: boolean;
  readonly detailsHeight: number;
  /** Width of the commit-message column beside the changed files (bottom layout). */
  readonly detailsLeftWidth: number;
  readonly filesMode: FilesMode;
  /** The graph column's width when the user resized it; `undefined` sizes it to the lanes (as the desktop). */
  readonly graphWidth: number | undefined;
  readonly columns: ColumnLayout;
}

export const DEFAULT_VIEW_STATE: ViewState = {
  selectedIds: [],
  filter: DEFAULT_REVISION_FILTER,
  detailsOpen: false,
  detailsHeight: 300,
  detailsLeftWidth: 420,
  filesMode: "list",
  graphWidth: undefined,
  columns: DEFAULT_COLUMNS,
};

export const MIN_DETAILS_HEIGHT = 140;

/** Narrowest either column of the details pane may get when dragging the vertical splitter. */
export const MIN_DETAILS_COLUMN_WIDTH = 160;

/** The primary selection: what the details pane shows. */
export function primaryId(view: ViewState): string | undefined {
  return view.selectedIds[0];
}

const TEXT_KINDS: readonly TextFilterKind[] = ["message", "author", "committer", "diff"];
const SCOPES: readonly BranchScope[] = ["all", "current", "filtered"];
const COLUMN_IDS: readonly ColumnId[] = ["author", "date", "id"];

type Reader = Record<string, unknown>;

function text(record: Reader, key: string, fallback: string): string {
  return typeof record[key] === "string" ? (record[key] as string) : fallback;
}

function flag(record: Reader, key: string, fallback: boolean): boolean {
  return typeof record[key] === "boolean" ? (record[key] as boolean) : fallback;
}

function choice<T extends string>(record: Reader, key: string, options: readonly T[], fallback: T): T {
  const value = record[key];
  return options.includes(value as T) ? (value as T) : fallback;
}

function asRecord(value: unknown): Reader {
  return typeof value === "object" && value !== null ? (value as Reader) : {};
}

function parseAdvanced(saved: unknown): AdvancedFilterModel {
  const record = asRecord(saved);
  const optionalText = (key: string): Partial<Record<string, string>> =>
    typeof record[key] === "string" && (record[key] as string).length > 0
      ? { [key]: record[key] as string }
      : {};
  return {
    ...optionalText("since"),
    ...optionalText("until"),
    ...optionalText("author"),
    ...optionalText("committer"),
    ...optionalText("message"),
    ...optionalText("diff"),
    ...(typeof record["limit"] === "number" && record["limit"] > 0 ? { limit: record["limit"] } : {}),
    ...(record["hideMerges"] === true ? { hideMerges: true } : {}),
  };
}

/**
 * The saved filter. A state saved by the first version had `filterText` / `allBranches` / `firstParentOnly` /
 * `hideMerges` at the top level: those are carried over so an upgrade keeps what the user had.
 */
function parseFilter(saved: Reader): RevisionFilterModel {
  const record = asRecord(saved["filter"]);
  if (saved["filter"] === undefined && ("filterText" in saved || "allBranches" in saved)) {
    return {
      ...DEFAULT_REVISION_FILTER,
      text: text(saved, "filterText", ""),
      scope: saved["allBranches"] === false ? "current" : "all",
      firstParentOnly: flag(saved, "firstParentOnly", false),
      advanced: saved["hideMerges"] === true ? { hideMerges: true } : {},
    };
  }
  return {
    text: text(record, "text", ""),
    textKind: choice(record, "textKind", TEXT_KINDS, "message"),
    // A state saved before the search toggles existed has none of them: all off, which is how the field behaved
    matchCase: flag(record, "matchCase", false),
    wholeWord: flag(record, "wholeWord", false),
    regex: flag(record, "regex", false),
    smart: flag(record, "smart", false),
    scope: choice(record, "scope", SCOPES, "all"),
    branchFilter: text(record, "branchFilter", ""),
    pathFilter: text(record, "pathFilter", ""),
    reflog: flag(record, "reflog", false),
    firstParentOnly: flag(record, "firstParentOnly", false),
    advanced: parseAdvanced(record["advanced"]),
  };
}

function parseColumns(saved: unknown): ColumnLayout {
  const record = asRecord(saved);
  const widths = asRecord(record["widths"]);
  const width = (id: ColumnId): number =>
    typeof widths[id] === "number"
      ? Math.max(MIN_COLUMN_WIDTH, widths[id] as number)
      : DEFAULT_COLUMNS.widths[id];
  const hidden = Array.isArray(record["hidden"])
    ? (record["hidden"] as unknown[]).filter((id): id is ColumnId => COLUMN_IDS.includes(id as ColumnId))
    : [];
  return { widths: { author: width("author"), date: width("date"), id: width("id") }, hidden };
}

function parseSelection(record: Reader): readonly string[] {
  if (Array.isArray(record["selectedIds"])) {
    return (record["selectedIds"] as unknown[]).filter((id): id is string => typeof id === "string");
  }
  // The first version kept a single `selectedId`
  return typeof record["selectedId"] === "string" ? [record["selectedId"]] : [];
}

/** Merges whatever was saved with the defaults, ignoring fields of the wrong type (an older version's state). */
export function parseViewState(saved: unknown): ViewState {
  if (typeof saved !== "object" || saved === null) {
    return DEFAULT_VIEW_STATE;
  }
  const record = saved as Reader;
  const height =
    typeof record["detailsHeight"] === "number"
      ? Math.max(MIN_DETAILS_HEIGHT, record["detailsHeight"])
      : DEFAULT_VIEW_STATE.detailsHeight;
  return {
    selectedIds: parseSelection(record),
    filter: parseFilter(record),
    detailsOpen: flag(record, "detailsOpen", DEFAULT_VIEW_STATE.detailsOpen),
    detailsHeight: height,
    detailsLeftWidth:
      typeof record["detailsLeftWidth"] === "number"
        ? Math.max(MIN_DETAILS_COLUMN_WIDTH, record["detailsLeftWidth"])
        : DEFAULT_VIEW_STATE.detailsLeftWidth,
    filesMode: record["filesMode"] === "tree" ? "tree" : "list",
    graphWidth:
      typeof record["graphWidth"] === "number" && record["graphWidth"] > 0 ? record["graphWidth"] : undefined,
    columns: parseColumns(record["columns"]),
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
