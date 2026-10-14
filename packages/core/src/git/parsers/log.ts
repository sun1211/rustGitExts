/**
 * Parses `git log`/`git stash list` output in the Contract format (`formats.ts`,
 * `LOG_RECORD_FORMAT`/`STASH_RECORD_FORMAT`, `-z`-terminated). Original: `RevisionReader`.
 *
 * Pure: takes already-decoded text (the execution layer decodes raw git bytes with the repo's
 * configured encoding via `TextCodec` before parsing — convention §7, "bytes stay bytes until a
 * parser decodes them"). Never called with raw `Uint8Array` here.
 */
import { parseObjectId, tryParseObjectId, type ObjectId } from "../../domain/primitives.js";
import type { GitRevision } from "../../domain/models/revision.js";
import type { Stash } from "../../domain/models/stash.js";
import { LOG_RECORD_HEADER_FIELD_COUNT } from "../formats.js";

const RECORD_SEPARATOR = "\0";

function splitRecords(text: string): readonly string[] {
  // `-z` terminates every record with NUL, including the last one, so the trailing split
  // produces one empty string we must drop.
  const records = text.split(RECORD_SEPARATOR);
  if (records.length > 0 && records[records.length - 1] === "") {
    records.pop();
  }
  return records;
}

interface ParsedHeaderFields {
  readonly objectId: ObjectId;
  readonly treeId: ObjectId | undefined;
  readonly parentIds: readonly ObjectId[];
  readonly authorUnixTime: number;
  readonly commitUnixTime: number;
  readonly author: string;
  readonly authorEmail: string;
  readonly committer: string;
  readonly committerEmail: string;
  readonly bodyLines: readonly string[];
}

/** Splits one record's lines into the 9 fixed header fields plus the remaining body lines. */
function parseHeaderFields(lines: readonly string[]): ParsedHeaderFields | undefined {
  if (lines.length < LOG_RECORD_HEADER_FIELD_COUNT) {
    // Truncated/malformed record (e.g. the stream was cut mid-batch) — the caller skips it.
    return undefined;
  }
  const objectId = tryParseObjectId(lines[0]);
  if (objectId === undefined) {
    return undefined;
  }
  const parentsField = lines[2] ?? "";
  return {
    objectId,
    treeId: tryParseObjectId(lines[1]),
    parentIds: parentsField.length === 0 ? [] : parentsField.split(" ").map(parseObjectId),
    authorUnixTime: Number.parseInt(lines[3] ?? "0", 10) || 0,
    commitUnixTime: Number.parseInt(lines[4] ?? "0", 10) || 0,
    author: lines[5] ?? "",
    authorEmail: lines[6] ?? "",
    committer: lines[7] ?? "",
    committerEmail: lines[8] ?? "",
    bodyLines: lines.slice(LOG_RECORD_HEADER_FIELD_COUNT),
  };
}

/** `%B` includes a trailing blank line git adds after the message; strip exactly that one. */
function trimTrailingBlankLine(lines: readonly string[]): readonly string[] {
  if (lines.length > 0 && lines[lines.length - 1] === "") {
    return lines.slice(0, -1);
  }
  return lines;
}

function buildRevision(fields: ParsedHeaderFields, reflogSelector: string | undefined): GitRevision {
  const bodyLines = trimTrailingBlankLine(fields.bodyLines);
  const subject = bodyLines[0] ?? "";
  const hasMultiLineMessage = bodyLines.length > 1;
  const body = bodyLines.join("\n");
  return {
    objectId: fields.objectId,
    // Refs are joined from a separate for-each-ref read (formats.ts LOG_RECORD_FORMAT doc).
    refs: [],
    parentIds: fields.parentIds,
    treeId: fields.treeId,
    author: fields.author.length > 0 ? fields.author : undefined,
    authorEmail: fields.authorEmail.length > 0 ? fields.authorEmail : undefined,
    authorUnixTime: fields.authorUnixTime,
    committer: fields.committer.length > 0 ? fields.committer : undefined,
    committerEmail: fields.committerEmail.length > 0 ? fields.committerEmail : undefined,
    commitUnixTime: fields.commitUnixTime,
    subject,
    // Only store an explicit body when it differs from "just the subject" (memory optimization
    // the original also makes — see GitRevision.Body's lazy getter).
    body: hasMultiLineMessage ? body : undefined,
    hasMultiLineMessage,
    notes: undefined,
    isAutostash: false,
    reflogSelector,
  };
}

/** Parses `-z`-terminated `git log --pretty=format:<LOG_RECORD_FORMAT>` output into revisions. */
export function parseLogOutput(text: string): readonly GitRevision[] {
  const revisions: GitRevision[] = [];
  for (const record of splitRecords(text)) {
    const revision = parseLogRecord(record);
    if (revision !== undefined) {
      revisions.push(revision);
    }
  }
  return revisions;
}

/**
 * One record of that output (the text between two NULs), or `undefined` when it is truncated or
 * malformed. Lets a reader parse records as they stream in instead of waiting for the whole log.
 */
export function parseLogRecord(record: string): GitRevision | undefined {
  const fields = parseHeaderFields(record.split("\n"));
  if (fields === undefined) {
    return undefined;
  }
  return buildRevision(fields, undefined);
}

const STASH_SELECTOR_PATTERN = /^stash@\{(\d+)\}$/;

/** Parses `-z`-terminated `git stash list --pretty=format:<STASH_RECORD_FORMAT>` output. */
export function parseStashListOutput(text: string): readonly Stash[] {
  const stashes: Stash[] = [];
  for (const record of splitRecords(text)) {
    const lines = record.split("\n");
    const reflogSelector = lines[0] ?? "";
    const fields = parseHeaderFields(lines.slice(1));
    if (fields === undefined) {
      continue;
    }
    const match = STASH_SELECTOR_PATTERN.exec(reflogSelector);
    const index = match?.[1] !== undefined ? Number.parseInt(match[1], 10) : stashes.length;
    stashes.push({
      index,
      reflogSelector,
      message: trimTrailingBlankLine(fields.bodyLines).join("\n"),
      objectId: fields.objectId,
    });
  }
  return stashes;
}
