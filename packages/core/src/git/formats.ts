/**
 * Contract output formats (architect §9, convention §14): fixed `--pretty=format:`/`--porcelain`
 * strings shared between the commands that request them and the parsers that read them, so the
 * two can never drift apart.
 */

/** Marks the start of the notes block appended after the body, in the log Contract format. */
export const LOG_NOTES_MARKER = "Νоtеʂ:";

/**
 * The log record format (loosely modelled on the original's `RevisionReader._fullFormat`, but
 * intentionally simplified — see deviations below): object id, tree id, space-separated parent
 * ids, author unix time, committer unix time, author name, author email, committer name, committer
 * email, then the raw body. Every header field is `%n`-separated so the parser can split on
 * newlines; the whole record is terminated by `-z` (NUL), never by relying on `%n` alone, because
 * commit bodies themselves contain newlines.
 *
 * Deviations from the original format: (1) refs (`%D`) are left out — `RevisionService` joins
 * revisions to refs from a separate `for-each-ref` read instead of parsing git's decorated-name
 * text, which is not a stable machine format. (2) notes aren't embedded; `HistoryToolsService`
 * loads them lazily per-commit with `git notes show`, since most revisions never have any.
 */
export const LOG_RECORD_FORMAT = ["%H", "%T", "%P", "%at", "%ct", "%aN", "%aE", "%cN", "%cE"].join("%n") + "%n%B";

/** Number of `%n`-separated header fields before the body, in {@link LOG_RECORD_FORMAT}. */
export const LOG_RECORD_HEADER_FIELD_COUNT = 9;

/** `git stash list` entries need their `stash@{N}` selector; `%gd` (reflog selector) is prepended. */
export const STASH_RECORD_FORMAT = "%gd%n" + LOG_RECORD_FORMAT;

/** `git status --porcelain=2 -z` (convention §11.2): the only status format core parses. */
export const STATUS_PORCELAIN_VERSION = "2";

/**
 * `for-each-ref`/`show-ref` field order used to build a `GitRef` without extra parsing. An
 * annotated tag's `%(objectname)` is the tag object, not the commit it marks, so the peeled
 * `%(*objectname)` is preferred — that is the id a history grid decorates.
 */
export const REF_FORMAT = ["%(if)%(*objectname)%(then)%(*objectname)%(else)%(objectname)%(end)", "%(refname)"].join("%09");
