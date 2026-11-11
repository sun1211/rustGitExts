/**
 * What the index keeps of one commit (ADR 0019): the display fields a result row needs, the text the
 * literal checks read, and the weighted term counts BM25 ranks. A commit's content never changes, so a
 * `SearchDoc` stays valid for as long as its id is reachable.
 */
import { isArtificialRevision, type GitRevision } from "../../domain/models/revision.js";
import type { ObjectId } from "../../domain/primitives.js";
import { SEARCH_DOC_TEXT_MAX_CHARS } from "./limits.js";
import { tokenize } from "./tokenizer.js";

export interface SearchDoc {
  readonly id: ObjectId;
  readonly subject: string;
  readonly author: string | undefined;
  readonly authorEmail: string | undefined;
  readonly committer: string | undefined;
  readonly committerEmail: string | undefined;
  /** Author time, Unix seconds. */
  readonly unixTime: number;
  /** The whole message (subject first), cut to `SEARCH_DOC_TEXT_MAX_CHARS`; what snippets are taken from. */
  readonly message: string;
  /** Message and author name with runs of whitespace collapsed: what a phrase or an exclusion is looked up in. */
  readonly haystack: string;
}

/** BM25 field boosts: a word in the subject says more about a commit than one deep in its body. */
const SUBJECT_BOOST = 3;
const AUTHOR_BOOST = 2;
const BODY_BOOST = 1;

/** The doc for `revision`, or `undefined` for the artificial working-tree / index rows, which are not commits. */
export function toSearchDoc(revision: GitRevision): SearchDoc | undefined {
  if (isArtificialRevision(revision)) {
    return undefined;
  }
  // A single-line message has no stored body: the subject is the whole message
  const message = (revision.body ?? revision.subject).slice(0, SEARCH_DOC_TEXT_MAX_CHARS);
  const authorName = revision.author ?? "";
  return {
    id: revision.objectId,
    subject: revision.subject,
    author: revision.author,
    authorEmail: revision.authorEmail,
    committer: revision.committer,
    committerEmail: revision.committerEmail,
    unixTime: revision.authorUnixTime,
    message,
    haystack: `${message} ${authorName}`.replace(/\s+/g, " ").trim(),
  };
}

/** The weighted term frequencies BM25 indexes for `doc`: subject ×3, author ×2, rest of the message ×1. */
export function termFrequencies(doc: SearchDoc): Map<string, number> {
  const frequencies = new Map<string, number>();
  const add = (text: string, boost: number): void => {
    for (const term of tokenize(text)) {
      frequencies.set(term, (frequencies.get(term) ?? 0) + boost);
    }
  };
  add(doc.subject, SUBJECT_BOOST);
  add(doc.author ?? "", AUTHOR_BOOST);
  // The message starts with the subject, which is already counted at its own boost
  const rest = doc.message.startsWith(doc.subject) ? doc.message.slice(doc.subject.length) : doc.message;
  add(rest, BODY_BOOST);
  return frequencies;
}

/** The text a vector is made from: subject and body, without the author (a name says nothing about the change). */
export function embeddingTextOf(doc: SearchDoc): string {
  return doc.message;
}
