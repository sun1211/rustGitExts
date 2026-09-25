/**
 * Revision links (the original's `ExternalLinksParser`): user-defined regex rules that turn issue
 * ids and the like found in a commit message or branch name into URLs (the "Revision links"
 * settings page). Pure: definitions in, links out.
 */
/** Key of the `AppSettings.values` entry holding the JSON-encoded link definitions. */
export const LINK_DEFINITIONS_SETTING_KEY = "links.definitions";

export const LINK_SEARCH_TARGETS = ["message", "localBranch", "remoteBranch"] as const;
export type LinkSearchTarget = (typeof LINK_SEARCH_TARGETS)[number];

export interface LinkDefinition {
  readonly name: string;
  readonly category: string;
  readonly enabled: boolean;
  readonly searchIn: readonly LinkSearchTarget[];
  /** Regex matched against the searched text; each match yields one link. */
  readonly searchPattern: string;
  /** Optional second regex applied to a match to extract the token substituted into the URL. */
  readonly nestedPattern: string;
  /** URL with `{0}` replaced by the (nested) match; `{1}`… by further capture groups. */
  readonly urlTemplate: string;
}

export interface RevisionLink {
  readonly caption: string;
  readonly url: string;
}

export interface LinkContext {
  readonly message: string;
  readonly localBranches: readonly string[];
  readonly remoteBranches: readonly string[];
}

export function parseLinkDefinitions(json: string | undefined): readonly LinkDefinition[] {
  if (json === undefined || json.length === 0) {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(json);
    if (!Array.isArray(parsed)) {
      return [];
    }
    return parsed.filter(isLinkDefinition);
  } catch {
    return [];
  }
}

function isLinkDefinition(value: unknown): value is LinkDefinition {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const candidate = value as Record<string, unknown>;
  return (
    typeof candidate["name"] === "string" &&
    typeof candidate["category"] === "string" &&
    typeof candidate["enabled"] === "boolean" &&
    Array.isArray(candidate["searchIn"]) &&
    typeof candidate["searchPattern"] === "string" &&
    typeof candidate["nestedPattern"] === "string" &&
    typeof candidate["urlTemplate"] === "string"
  );
}

/** Returns the links `definitions` find in `context`, without duplicates. An invalid regex is skipped, never thrown. */
export function findRevisionLinks(definitions: readonly LinkDefinition[], context: LinkContext): readonly RevisionLink[] {
  const found = new Map<string, RevisionLink>();
  for (const definition of definitions) {
    if (!definition.enabled || definition.searchPattern.length === 0 || definition.urlTemplate.length === 0) {
      continue;
    }
    for (const text of textsToSearch(definition, context)) {
      for (const link of matchesFor(definition, text)) {
        found.set(link.url, link);
      }
    }
  }
  return [...found.values()];
}

function textsToSearch(definition: LinkDefinition, context: LinkContext): readonly string[] {
  const texts: string[] = [];
  if (definition.searchIn.includes("message")) {
    texts.push(context.message);
  }
  if (definition.searchIn.includes("localBranch")) {
    texts.push(...context.localBranches);
  }
  if (definition.searchIn.includes("remoteBranch")) {
    texts.push(...context.remoteBranches);
  }
  return texts;
}

function matchesFor(definition: LinkDefinition, text: string): readonly RevisionLink[] {
  const search = compile(definition.searchPattern, "g");
  if (search === undefined) {
    return [];
  }
  const nested = definition.nestedPattern.length > 0 ? compile(definition.nestedPattern, "") : undefined;
  const links: RevisionLink[] = [];
  for (const match of text.matchAll(search)) {
    const captured = match[0];
    const token = nested === undefined ? captured : (nested.exec(captured)?.[0] ?? captured);
    // `{0}` is the token; `{1}`… are the search pattern's own capture groups.
    const url = definition.urlTemplate.replace(/\{(\d+)\}/g, (_whole, index: string) => (index === "0" ? token : (match[Number(index)] ?? "")));
    links.push({ caption: captured, url });
  }
  return links;
}

function compile(pattern: string, flags: string): RegExp | undefined {
  try {
    return new RegExp(pattern, flags);
  } catch {
    return undefined;
  }
}

/** Starter definitions for the "Add" menu of the settings page (GitHub / Jira style trackers). */
export const LINK_TEMPLATES: readonly LinkDefinition[] = [
  { name: "GitHub issue", category: "GitHub", enabled: true, searchIn: ["message"], searchPattern: "#\\d+", nestedPattern: "\\d+", urlTemplate: "https://github.com/OWNER/REPO/issues/{0}" },
  { name: "Jira issue", category: "Jira", enabled: true, searchIn: ["message", "localBranch"], searchPattern: "[A-Z][A-Z0-9]+-\\d+", nestedPattern: "", urlTemplate: "https://YOURCOMPANY.atlassian.net/browse/{0}" },
];
