/**
 * English function words, dropped from the *query* side of the keyword signal only (ADR 0019). The
 * index keeps every word, so a quoted phrase such as "retry the fetch" still matches literally; what
 * this prevents is a natural-language query such as "reconnect after timeout" being answered, when no
 * commit has the content words, by whichever commits happen to contain "after": a junk keyword
 * ranking that would then tie with a good semantic one.
 */
const STOP_WORDS: ReadonlySet<string> = new Set([
  "a", "about", "after", "again", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be", "because", "been", "before", "being", "between", "both", "but", "by",
  "can", "could", "did", "do", "does", "doing", "done", "down", "during", "each", "few", "for", "from", "further", "had", "has", "have", "having", "he", "her", "here", "hers", "him",
  "his", "how", "i", "if", "in", "into", "is", "it", "its", "itself", "just", "me", "more", "most", "my", "no", "nor", "not", "now", "of", "off", "on", "once", "only", "or", "other",
  "our", "ours", "out", "over", "own", "same", "she", "should", "so", "some", "such", "than", "that", "the", "their", "theirs", "them", "then", "there", "these", "they", "this",
  "those", "through", "to", "too", "under", "until", "up", "very", "was", "we", "were", "what", "when", "where", "which", "while", "who", "whom", "why", "will", "with", "would",
  "you", "your", "yours",
]);

/** `true` for a word that carries no topic on its own (compared in lower case). */
export function isStopWord(word: string): boolean {
  return STOP_WORDS.has(word.toLowerCase());
}

/**
 * `words` without the stop words, unless that would leave nothing: a query made only of function words
 * ("to be or not to be") is searched as typed rather than answered with an empty keyword signal.
 */
export function removeStopWords(words: readonly string[]): readonly string[] {
  const content = words.filter((word) => !isStopWord(word));
  return content.length > 0 ? content : words;
}
