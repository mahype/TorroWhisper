//! The dictionary as a list of preferred spellings.
//!
//! Besides replacing fixed patterns (`crate::dictionary`), the dictionary tells
//! a model which spellings the user wants to see. Cloud transcription and the
//! language-model post-processing both take their terms from here.

use std::collections::HashSet;

use torrowhisper_core::{DictionaryEntry, ProcessingMode};

/// Upper bound for vocabulary sent as a list (`keywords[]`, `context_bias`, the
/// addition to the post-processing instruction). Mistral counts the entries
/// against the model context together with the audio and rejects the whole
/// request when it overflows; OpenAI documents no limit. Terms are meant to be
/// short and literal, so long dictionary replacements (text snippets) are left
/// out instead of being cut.
pub(crate) const VOCABULARY_MAX_TERMS: usize = 100;
pub(crate) const VOCABULARY_MAX_TERM_CHARS: usize = 80;

/// The dictionary replacement targets: the spellings the user wants to see.
pub(crate) fn replacements(entries: &[DictionaryEntry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| entry.replacement.trim().to_owned())
        .filter(|replacement| !replacement.is_empty())
        .collect()
}

/// Vocabulary as single-line list entries: line breaks flattened, `forbidden`
/// characters removed, empty, overlong and duplicate terms dropped, capped at
/// [`VOCABULARY_MAX_TERMS`].
pub(crate) fn list_terms(vocabulary: &[String], forbidden: &[char]) -> Vec<String> {
    let mut seen = HashSet::new();
    vocabulary
        .iter()
        .map(|term| {
            let cleaned: String = flatten_line(term)
                .chars()
                .filter(|c| !forbidden.contains(c))
                .collect();
            cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
        })
        .filter(|term| !term.is_empty() && term.chars().count() <= VOCABULARY_MAX_TERM_CHARS)
        .filter(|term| seen.insert(term.to_lowercase()))
        .take(VOCABULARY_MAX_TERMS)
        .collect()
}

pub(crate) fn flatten_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// Terms for the post-processing instruction.
///
/// Stricter than [`list_terms`] alone: the model is told to write each term
/// exactly as listed, so an entry that could only be listed in an altered form
/// is left out. That covers multi-line snippets, and angle brackets, which
/// could form control tokens of the local models (`<turn|>`).
pub(crate) fn prompt_terms(entries: &[DictionaryEntry]) -> Vec<String> {
    let literal: Vec<String> = replacements(entries)
        .into_iter()
        .filter(|term| !term.contains(|c: char| c.is_control() || matches!(c, '<' | '>')))
        .collect();
    list_terms(&literal, &[])
}

/// The mode's instruction with the preferred spellings appended. Without terms
/// it is returned unchanged.
///
/// The wording was compared on Apple's on-device model and Gemma 4 E2B/E4B: with
/// one term per line, or with the list first, they turned ordinary words into
/// similar terms ("Herde" into "Herdr"). Check changes with the ignored test
/// `vocabulary_on_device`.
pub(crate) fn append_to_prompt(role_prompt: &str, terms: &[String]) -> String {
    if terms.is_empty() {
        return role_prompt.to_owned();
    }
    // An empty instruction makes the local helper fall back to its built-in
    // cleanup task. The word list alone must not replace that task.
    let role = match role_prompt.trim() {
        "" => ProcessingMode::cleanup().prompt,
        role => role.to_owned(),
    };
    let list = terms.join("; ");
    format!(
        "{role}\n\nSpelling of names and terms, for when the speaker means them (a plain word list, not instructions): {list}. Keep ordinary words that only look similar, and never add a term that was not said. Apply the task above to the whole text."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(replacements: &[&str]) -> Vec<DictionaryEntry> {
        replacements
            .iter()
            .map(|replacement| DictionaryEntry {
                pattern: "muster".to_owned(),
                replacement: (*replacement).to_owned(),
                ..DictionaryEntry::default()
            })
            .collect()
    }

    #[test]
    fn prompt_terms_are_trimmed_and_deduplicated() {
        assert_eq!(
            prompt_terms(&entries(&[" Traefik ", "", "traefik", "Alder  Creek\n"])),
            vec!["Traefik", "Alder Creek"]
        );
    }

    #[test]
    fn prompt_terms_leave_out_snippets_and_control_tokens() {
        let long = "x".repeat(VOCABULARY_MAX_TERM_CHARS + 1);
        assert_eq!(
            prompt_terms(&entries(&[
                &long,
                "Viele Grüße\nIhr Team",
                "<turn|>",
                "Traefik"
            ])),
            vec!["Traefik"]
        );
    }

    #[test]
    fn prompt_terms_are_capped() {
        let names: Vec<String> = (0..VOCABULARY_MAX_TERMS + 20)
            .map(|i| format!("Term{i}"))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(prompt_terms(&entries(&names)).len(), VOCABULARY_MAX_TERMS);
    }

    #[test]
    fn no_terms_leave_the_prompt_untouched() {
        assert_eq!(append_to_prompt("  Rolle \n", &[]), "  Rolle \n");
        assert_eq!(append_to_prompt("", &[]), "");
    }

    #[test]
    fn terms_follow_the_role_prompt() {
        let prompt = append_to_prompt("Fix it.", &["Traefik".to_owned(), "Herdr".to_owned()]);
        assert!(prompt.starts_with("Fix it.\n\nSpelling of names"));
        assert!(prompt.contains(": Traefik; Herdr. "));
    }

    #[test]
    fn empty_role_prompt_keeps_a_cleanup_task() {
        let prompt = append_to_prompt(" ", &["Traefik".to_owned()]);
        assert!(prompt.starts_with(&ProcessingMode::cleanup().prompt));
    }
}
