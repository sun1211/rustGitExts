/**
 * `TextDocumentContentProvider` for the `gitext:` scheme (V2-03): serves a file at a revision, in the
 * index (`:0`) or nothing (`empty`), straight from core, so the native diff editor can compare any
 * two states read-only.
 */
import * as vscode from "vscode";
import type { WorkspaceService } from "@gitext/core/services";
import { EMPTY_REF, GITEXT_SCHEME, parseGitextUri } from "./uri-codec.js";

export class GitextContentProvider implements vscode.TextDocumentContentProvider {
  private readonly workspace: () => WorkspaceService | undefined;
  private readonly log: (line: string) => void;

  constructor(workspace: () => WorkspaceService | undefined, log: (line: string) => void) {
    this.workspace = workspace;
    this.log = log;
  }

  register(): vscode.Disposable {
    return vscode.workspace.registerTextDocumentContentProvider(GITEXT_SCHEME, this);
  }

  async provideTextDocumentContent(uri: vscode.Uri): Promise<string> {
    const parts = parseGitextUri(uri.path, uri.query);
    if (parts === undefined || parts.ref === EMPTY_REF) {
      return "";
    }
    const workspace = this.workspace();
    if (workspace === undefined) {
      return "";
    }
    try {
      // `probe` builds a repository handle without opening a session or changing the active repository
      return await workspace.probe(parts.repo).getFileContent(parts.ref, parts.path);
    } catch (error) {
      // The path may not exist at this revision (a root commit's missing parent, a file added later): an empty side is correct
      this.log(
        `gitext: no content for ${parts.path} at ${parts.ref} (${error instanceof Error ? error.message.split("\n")[0] : "unknown error"})`,
      );
      return "";
    }
  }
}
