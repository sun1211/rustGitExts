/**
 * `@gitext/react`: hooks over core stores/services via the service API (architect §4.3, §5.3).
 * Written against a typed client interface, so it works identically over Electron IPC, a future
 * WebSocket, or in-process services (convention §5.3). No DOM-specific imports beyond React itself.
 */
import { createContext, createElement, useContext, type ReactElement, type ReactNode } from "react";
import type { GitRevision, ObjectId } from "@gitext/core/domain";
import type { GitRef } from "@gitext/core/domain";
import type { GitItemStatus } from "@gitext/core/domain";
import type { RepoState } from "@gitext/core/domain";
import type { RevisionFilter } from "@gitext/core/features";
import type { AppSettings } from "@gitext/core/features";
import type { GraphRow } from "@gitext/core/features";
import type { OperationResult } from "@gitext/core/engines";
import type { CommitOptions, IncrementalPageOptions } from "@gitext/core/services";

/** The service surface hooks call — matches the method names the desktop/agent host registers. */
export interface GitExtServices {
  /** With `incremental`, the page may hold only the rows after the base's first `reused` ones (core `RevisionService.getRevisions`). */
  getRevisions(
    filter: RevisionFilter,
    incremental?: IncrementalPageOptions,
  ): Promise<{ readonly revisions: readonly GitRevision[]; readonly graph: readonly GraphRow[]; readonly headId?: ObjectId; readonly token?: string; readonly reused?: number }>;
  getStatus(): Promise<readonly GitItemStatus[]>;
  getRefs(): Promise<readonly GitRef[]>;
  getRepoState(): Promise<RepoState>;
  commit(options: CommitOptions): Promise<OperationResult>;
  stageFiles(paths: readonly string[]): Promise<OperationResult>;
  unstageFiles(paths: readonly string[]): Promise<OperationResult>;
  getSettings(): Promise<AppSettings>;
  updateSettings(patch: Partial<AppSettings>): Promise<AppSettings>;
}

export interface GitExtClient {
  readonly services: GitExtServices;
  /** Subscribes to pushed event frames (`repoChanged`, ...); returns an unsubscribe function. */
  subscribeToEvents(listener: (name: string, payload: unknown) => void): () => void;
  /**
   * The id of the repository this client's queries read right now (`undefined` on the Dashboard, or for a
   * client that has a single repository). When set, a `repoChanged` event naming another repository is not
   * ours: background repository tabs keep their watchers, and their events must not reload the visible one.
   * A client that leaves it out gets every event, as before.
   */
  readonly currentRepoId?: () => string | undefined;
}

const GitExtClientContext = createContext<GitExtClient | undefined>(undefined);

export interface GitExtProviderProps {
  readonly client: GitExtClient;
  readonly children: ReactNode;
}

/** Makes `client` available to every `use*` hook below it in the tree. */
export function GitExtProvider(props: GitExtProviderProps): ReactElement {
  return createElement(GitExtClientContext.Provider, { value: props.client }, props.children);
}

/** The raw client, for advanced cases; most code should use the typed hooks instead. */
export function useGitExtClient(): GitExtClient {
  const client = useContext(GitExtClientContext);
  if (client === undefined) {
    throw new Error("useGitExtClient() called outside a <GitExtProvider>.");
  }
  return client;
}
