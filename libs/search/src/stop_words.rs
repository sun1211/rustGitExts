//! English function words, dropped from the *query* side of the keyword signal only (ADR 0019). The index keeps every
//! word, so a quoted phrase such as "retry the fetch" still matches literally. Ported: $SRC `stop-words.ts`.

use std::collections::HashSet;
use std::sync::OnceLock;

/// The 127 stop words, lower case.
const WORDS: &[&str] = &[
    "a", "about", "after", "again", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be",
    "because", "been", "before", "being", "between", "both", "but", "by", "can", "could", "did", "do",
    "does", "doing", "done", "down", "during", "each", "few", "for", "from", "further", "had", "has", "have",
    "having", "he", "her", "here", "hers", "him", "his", "how", "i", "if", "in", "into", "is", "it", "its",
    "itself", "just", "me", "more", "most", "my", "no", "nor", "not", "now", "of", "off", "on", "once",
    "only", "or", "other", "our", "ours", "out", "over", "own", "same", "she", "should", "so", "some",
    "such", "than", "that", "the", "their", "theirs", "them", "then", "there", "these", "they", "this",
    "those", "through", "to", "too", "under", "until", "up", "very", "was", "we", "were", "what", "when",
    "where", "which", "while", "who", "whom", "why", "will", "with", "would", "you", "your", "yours",
];

fn set() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| WORDS.iter().copied().collect())
}

/// `true` for a word that carries no topic on its own (compared in lower case).
pub fn is_stop_word(word: &str) -> bool {
    set().contains(word.to_lowercase().as_str())
}

/// `words` without the stop words, unless that would leave nothing: a query made only of function words is searched
/// as typed rather than answered with an empty keyword signal.
pub fn remove_stop_words(words: &[String]) -> Vec<String> {
    let content: Vec<String> = words.iter().filter(|word| !is_stop_word(word)).cloned().collect();
    if content.is_empty() {
        words.to_vec()
    } else {
        content
    }
}
