//! Corrects misheard dictionary terms before the text goes to Apple's
//! on-device model.
//!
//! That model reacts to any word list in the editing request: it then starts
//! sentences in lower case or translates them more often. So the terms are
//! settled first. Code finds the spots that resemble a term, the model answers
//! per spot whether the term is meant, and the editing request stays exactly
//! as it is without a dictionary. Terms the editing changed are put back. Pure
//! logic with an injected question, so it is testable without the model.

use std::ops::Range;

/// Each question is a model call of about a quarter second.
const MAX_QUESTIONS: usize = 8;

/// Terms shorter than this only match when spelled the same apart from case:
/// one changed letter turns "SAP" into many ordinary words.
const MIN_FUZZY_CHARS: usize = 5;

/// Characters around the spot that are shown to the model.
const CONTEXT_CHARS: usize = 120;

/// A spot in the text that may be a misheard term.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate<'t> {
    range: Range<usize>,
    term: &'t str,
    distance: usize,
}

/// Replaces what resembles one of `terms` and is confirmed by
/// `is_meant(context, heard, term)`. Everything else stays untouched.
pub(crate) fn correct(
    text: &str,
    terms: &[String],
    mut is_meant: impl FnMut(&str, &str, &str) -> bool,
) -> String {
    let mut answers: Vec<(String, &str, bool)> = Vec::new();
    let mut result = String::with_capacity(text.len());
    let mut copied = 0;
    for candidate in candidates(text, terms) {
        let heard = &text[candidate.range.clone()];
        let known = answers
            .iter()
            .find(|(asked, term, _)| asked == heard && *term == candidate.term)
            .map(|(_, _, meant)| *meant);
        let meant = match known {
            Some(meant) => meant,
            // Only case, spacing or "ä" for "ae" differ.
            None if candidate.distance == 0
                && candidate.term.chars().count() >= MIN_FUZZY_CHARS =>
            {
                true
            }
            None if answers.len() == MAX_QUESTIONS => false,
            None => {
                let meant = is_meant(context(text, &candidate.range), heard, candidate.term);
                answers.push((heard.to_owned(), candidate.term, meant));
                meant
            }
        };
        if meant {
            result.push_str(&text[copied..candidate.range.start]);
            result.push_str(candidate.term);
            copied = candidate.range.end;
        }
    }
    result.push_str(&text[copied..]);
    result
}

/// Puts back terms that `input` spelled as listed and the edited `output` no
/// longer contains ("Herdr" edited into "Herd"). Skips a term when `input` also
/// has an ordinary word like it, because the two cannot be told apart then.
pub(crate) fn restore(input: &str, output: &str, terms: &[String]) -> String {
    let lost: Vec<String> = terms
        .iter()
        .filter(|term| input.contains(term.as_str()) && !output.contains(term.as_str()))
        .filter(|term| candidates(input, std::slice::from_ref(*term)).is_empty())
        .cloned()
        .collect();
    correct(output, &lost, |_, _, _| true)
}

/// Spots that resemble a term, in text order and without overlaps. Text that
/// already contains a term as listed is left alone, also with an ending
/// ("Traefiks", "Traefik-Container"), and so is a term that only starts with a
/// capital letter ("Webpack" for "webpack" at the start of a sentence).
fn candidates<'t>(text: &str, terms: &'t [String]) -> Vec<Candidate<'t>> {
    let words = words(text);
    let exact: Vec<Range<usize>> = terms
        .iter()
        .flat_map(|term| {
            text.match_indices(term.as_str())
                .map(|(at, found)| at..at + found.len())
        })
        .filter(|range| words.iter().any(|word| word.start == range.start))
        .collect();
    let folded: Vec<(&str, usize, [Vec<char>; 2])> = terms
        .iter()
        .map(|term| (term.as_str(), self::words(term).len(), fold(term)))
        .filter(|(_, _, folds)| !folds[0].is_empty())
        .collect();
    let longest = folded.iter().map(|(_, words, _)| *words).max().unwrap_or(0) + 1;

    let mut found = Vec::new();
    for first in 0..words.len() {
        for last in first..words.len().min(first + longest) {
            if last > first && !joins_words(&text[words[last - 1].end..words[last].start]) {
                break;
            }
            let range = words[first].start..words[last].end;
            if exact.iter().any(|exact| overlap(exact, &range)) {
                break;
            }
            let heard = fold(&text[range.clone()]);
            for (term, term_words, folds) in &folded {
                if last - first > *term_words || is_capitalized(&text[range.clone()], term) {
                    continue;
                }
                let limit = match folds[0].len() {
                    len if len < MIN_FUZZY_CHARS => 0,
                    len => (len + 1) / 4,
                };
                let distance = heard
                    .iter()
                    .flat_map(|heard| folds.iter().map(move |fold| (heard, fold)))
                    .filter(|(heard, fold)| heard.len().abs_diff(fold.len()) <= limit)
                    .map(|(heard, fold)| edit_distance(heard, fold))
                    .min();
                if let Some(distance) = distance.filter(|distance| *distance <= limit) {
                    found.push(Candidate {
                        range: range.clone(),
                        term,
                        distance,
                    });
                }
            }
        }
    }

    // The closest match wins where several overlap.
    found.sort_by_key(|candidate| (candidate.distance, candidate.range.len()));
    let mut kept: Vec<Candidate> = Vec::new();
    for candidate in found {
        if !kept
            .iter()
            .any(|other| overlap(&other.range, &candidate.range))
        {
            kept.push(candidate);
        }
    }
    kept.sort_by_key(|candidate| candidate.range.start);
    kept
}

fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// Whether `heard` is `term` with a capital first letter.
fn is_capitalized(heard: &str, term: &str) -> bool {
    let mut rest = term.chars();
    rest.next().is_some_and(|first| {
        heard
            .strip_suffix(rest.as_str())
            .is_some_and(|start| start.chars().eq(first.to_uppercase()))
    })
}

fn joins_words(gap: &str) -> bool {
    gap.chars().all(|c| c == ' ' || c == '-')
}

/// Byte ranges of the runs of letters and digits.
fn words(text: &str) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, ch) in text.char_indices() {
        match (ch.is_alphanumeric(), start) {
            (true, None) => start = Some(index),
            (false, Some(begin)) => {
                words.push(begin..index);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(begin) = start {
        words.push(begin..text.len());
    }
    words
}

/// Letters and digits in lower case, once with "ä" as "ae" and once as "a":
/// "Träfik" is close to "Traefik", "Härder" to "Herdr".
fn fold(text: &str) -> [Vec<char>; 2] {
    let lower: Vec<char> = text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let spell_out = |with_e: bool| {
        let mut out = Vec::with_capacity(lower.len());
        for &ch in &lower {
            let base = match ch {
                'ä' => 'a',
                'ö' => 'o',
                'ü' => 'u',
                'ß' => {
                    out.extend(['s', 's']);
                    continue;
                }
                other => {
                    out.push(other);
                    continue;
                }
            };
            out.push(base);
            if with_e {
                out.push('e');
            }
        }
        out
    };
    [spell_out(true), spell_out(false)]
}

/// Levenshtein distance.
fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let substitute = diagonal + usize::from(x != y);
            diagonal = row[j + 1];
            row[j + 1] = substitute.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

/// The text around `range`, cut at character boundaries.
fn context<'a>(text: &'a str, range: &Range<usize>) -> &'a str {
    let start = text[..range.start]
        .char_indices()
        .rev()
        .take(CONTEXT_CHARS)
        .last()
        .map_or(range.start, |(index, _)| index);
    let end = text[range.end..]
        .char_indices()
        .nth(CONTEXT_CHARS)
        .map_or(text.len(), |(index, _)| range.end + index);
    text[start..end].trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(terms: &[&str]) -> Vec<String> {
        terms.iter().map(|term| (*term).to_owned()).collect()
    }

    fn heard(text: &str, list: &[&str]) -> Vec<(String, String)> {
        let list = terms(list);
        candidates(text, &list)
            .into_iter()
            .map(|c| (text[c.range].to_owned(), c.term.to_owned()))
            .collect()
    }

    fn pair(heard: &str, term: &str) -> (String, String) {
        (heard.to_owned(), term.to_owned())
    }

    #[test]
    fn similar_sounding_variants_are_found() {
        let list = [
            "Traefik",
            "Kubernetes",
            "TorroWhisper",
            "Alder Creek Design",
        ];
        assert_eq!(
            heard(
                "wir haben träfik vor den kubernetis-cluster gestellt",
                &list
            ),
            vec![pair("träfik", "Traefik"), pair("kubernetis", "Kubernetes")]
        );
        assert_eq!(
            heard("toro whisper, sagt older creek design.", &list),
            vec![
                pair("toro whisper", "TorroWhisper"),
                pair("older creek design", "Alder Creek Design")
            ]
        );
    }

    #[test]
    fn ordinary_text_and_correct_spellings_raise_no_question() {
        let list = ["Traefik", "Herdr", "SAP"];
        assert!(heard("morgen um zehn treffen wir uns im büro", &list).is_empty());
        assert!(heard("Traefik, Traefiks und ein Traefik-Container", &list).is_empty());
        assert!(heard("Herdr a und die App", &list).is_empty());
        assert_eq!(heard("sap", &list), vec![pair("sap", "SAP")]);
    }

    #[test]
    fn other_dictionary_terms_are_not_rewritten() {
        assert!(heard("Meier kommt", &["Meyer", "Meier"]).is_empty());
    }

    #[test]
    fn only_confirmed_spots_change() {
        let list = terms(&["Traefik", "Herdr"]);
        let text = "Die Herde – ähm – steht.\n\nträfik läuft, träfik  lebt!";
        assert_eq!(
            correct(text, &list, |_, heard, _| {
                assert_eq!(heard, "Herde", "an equal spelling needs no question");
                false
            }),
            "Die Herde – ähm – steht.\n\nTraefik läuft, Traefik  lebt!"
        );
        assert_eq!(
            correct("träfig läuft", &list, |_, _, _| true),
            "Traefik läuft"
        );
        assert_eq!(correct("", &list, |_, _, _| true), "");
    }

    #[test]
    fn terms_lost_in_editing_are_restored() {
        let list = terms(&["Herdr", "npm", "Traefik"]);
        assert_eq!(
            restore("öffne bitte Herdr", "Öffne bitte Herd.", &list),
            "Öffne bitte Herdr."
        );
        // Never said, so "Herd" is an ordinary word.
        assert_eq!(
            restore("der herd ist an", "Der Herd ist an.", &list),
            "Der Herd ist an."
        );
        // Both were said: ambiguous, left alone.
        assert_eq!(
            restore("Herdr und der herd", "Herd und der Herd", &list),
            "Herd und der Herd"
        );
        // Capitalized at the start of the sentence.
        let webpack = terms(&["webpack"]);
        assert_eq!(
            correct("Webpack läuft", &webpack, |_, _, _| true),
            "Webpack läuft"
        );
        assert_eq!(
            restore("webpack läuft", "Webpack läuft.", &webpack),
            "Webpack läuft."
        );
        assert_eq!(restore("npm läuft", "Npm läuft.", &list), "Npm läuft.");
    }

    #[test]
    fn repeated_words_are_asked_once_and_questions_are_limited() {
        let list = terms(&["Traefik"]);
        let mut asked = 0;
        correct(&"träfig läuft. ".repeat(50), &list, |_, _, _| {
            asked += 1;
            true
        });
        assert_eq!(asked, 1);

        let names: Vec<String> = ('a'..='z').map(|c| format!("Servername{c}")).collect();
        let text = names.join(", ").replace("Server", "Serwer");
        let mut asked = 0;
        correct(&text, &names, |_, _, _| {
            asked += 1;
            true
        });
        assert_eq!(asked, MAX_QUESTIONS);
    }

    #[test]
    fn the_question_shows_only_nearby_text() {
        let text = format!("{}träfig{}", "ä ".repeat(500), " ü".repeat(500));
        let list = terms(&["Traefik"]);
        correct(&text, &list, |context, _, _| {
            assert!(context.contains("träfig"));
            assert!(context.chars().count() <= 2 * CONTEXT_CHARS + 6);
            false
        });
    }
}
