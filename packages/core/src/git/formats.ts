/**
 * Contract output formats (architect §9, convention §14): fixed `--pretty=format:`/`--porcelain`
 * strings shared between the commands that request them and the parsers that read them, so the
 * two can never drift apart.
 */

/** Marks the start of the notes block appended after the body, in the log Contract format. */
export const LOG_NOTES_MARKER = "Νоtеʂ:";

/**
 * The log record format (Original: `RevisionReader._fullFormat`): object id, tree id,
 * space-separated parent ids, author unix time, committer unix time, author name, author email,
 * committer name, committer email, ref (`%gD`, only meaningful for reflog walks), then the raw
 * body, then notes prefixed by the marker above. Every field is `%n`-separated so the parser can
 * split on newlines; the whole record is terminated by `-z` (NUL), never by relying on `%n` alone,
 * because commit bodies themselves contain newlines.
 */
export const LOG_RECORD_FORMAT = ["%H", "%T", "%P", "%at", "%ct", "%aN", "%aE", "%cN", "%cE", "%D"].join("%n") + "%n%B";

/** `git status --porcelain=2 -z` (convention §11.2): the only status format core parses. */
export const STATUS_PORCELAIN_VERSION = "2";

/** `for-each-ref`/`show-ref` field order used to build a `GitRef` without extra parsing. */
export const REF_FORMAT = ["%(objectname)", "%(refname)"].join("%09");
