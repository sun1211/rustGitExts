/**
 * `RevisionService` (architect §4.6): streaming history per filter, graph layout, "latest request
 * wins" cancellation (convention §11.3). Original counterpart drives `RevisionGridControl`.
 */
import type { GitRevision } from "../domain/models/revision.js";
import { layoutRevisionGraph, type GraphRow } from "../features/graph/index.js";
import { buildLogOptionsFromFilter, type RevisionFilter } from "../features/revision-filter/index.js";
import type { GitRepository } from "../engines/git-repository.js";

export interface RevisionPage {
  readonly revisions: readonly GitRevision[];
  readonly graph: readonly GraphRow[];
}

export class RevisionService {
  private readonly repository: GitRepository;
  /** The signal of the most recent call; an older call's result is dropped if a newer one started. */
  private latestSignal: AbortSignal | undefined;

  constructor(repository: GitRepository) {
    this.repository = repository;
  }

  /**
   * Reads revisions for `filter` and lays out the graph. "Latest request wins": if a newer call
   * starts before this one's stream finishes, this call's result is discarded (never returned).
   */
  async getRevisions(filter: RevisionFilter, signal?: AbortSignal): Promise<RevisionPage | undefined> {
    const mySignal = signal;
    this.latestSignal = mySignal;
    const options = buildLogOptionsFromFilter(filter);
    const revisions: GitRevision[] = [];
    for await (const batch of this.repository.readRevisions(options, mySignal)) {
      revisions.push(...batch);
    }
    // A newer call replaced this one while we were reading — drop our result silently.
    if (this.latestSignal !== mySignal) {
      return undefined;
    }
    return { revisions, graph: layoutRevisionGraph(revisions) };
  }
}
