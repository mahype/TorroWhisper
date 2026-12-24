//! Keeps the speaker's words when Apple's on-device model cleans up a text.
//!
//! The model swaps words for synonyms ("Fahrstuhl" becomes "Aufzug") and makes
//! up spellings ("Fensterbank" becomes "Fenstersbank"), however the request is
//! worded. So the edited text is compared with the dictation word by word: a
//! changed word stays only if it resembles the dictated one, as a corrected
//! recognition error does, and exists. Punctuation, capital letters, joined
//! words and left-out words stay as edited. Pure logic with an injected
//! dictionary, so it is testable without macOS.

use std::ops::Range;

/// How dictated words `dictated` turned into edited words `edited`.
struct Step {
    dictated: Range<usize>,
    edited: Range<usize>,
}

/// Returns `edited` with the words of `dictation` put back where the model
/// chose others, or `dictation` itself if more than half of it was reworded.
pub(crate) fn keep_wording(
    dictation: &str,
    edited: &str,
    is_word: impl Fn(&str) -> bool,
) -> String {
    let dictated_words = words(dictation);
    let edited_words = words(edited);
    let dictated: Vec<&str> = dictated_words
        .iter()
        .map(|w| &dictation[w.clone()])
        .collect();
    let new: Vec<&str> = edited_words.iter().map(|w| &edited[w.clone()]).collect();

    let steps = align(&dictated, &new);
    let verdicts: Vec<Verdict> = steps
        .iter()
        .map(|step| {
            let (old, new) = (&dictated[step.dictated.clone()], &new[step.edited.clone()]);
            judge(old, new, &is_word)
        })
        .collect();
    let reworded: usize = steps
        .iter()
        .zip(&verdicts)
        .filter(|(_, verdict)| **verdict == Verdict::Reworded)
        .map(|(step, _)| step.dictated.len())
        .sum();
    if reworded * 2 > dictated.len() {
        return dictation.trim().to_owned();
    }

    // Edited sentences, by the position of their words, that were reworded.
    let sentence = |edited_word: usize| {
        let end = edited_words
            .get(edited_word)
            .map_or(edited.len(), |w| w.start);
        edited[..end].matches(['.', '!', '?', '\n']).count()
    };
    let reworded_sentences: Vec<usize> = steps
        .iter()
        .zip(&verdicts)
        .filter(|(_, verdict)| **verdict == Verdict::Reworded)
        .map(|(step, _)| sentence(step.edited.start))
        .collect();

    let mut result = String::with_capacity(edited.len());
    let mut copied = 0;
    for (step, verdict) in steps.iter().zip(&verdicts) {
        if step.edited.is_empty() {
            // Left out. A repeated or filler word may go, but not the "an" of
            // "fängt an" when "beginnt" was put back to "fängt".
            let word = step.dictated.start;
            let repeated = [word.checked_sub(1), Some(word + 1)]
                .into_iter()
                .flatten()
                .filter_map(|next| dictated.get(next))
                .any(|next| same_letters(&[next], &dictated[step.dictated.clone()]));
            let previous = step.edited.start.checked_sub(1);
            // "20:15" or "www.example" contain what seems left out.
            let next = edited_words.get(step.edited.start);
            let around = [previous.map(|index| &edited_words[index]), next];
            let written_as_sign = around
                .into_iter()
                .flatten()
                .any(|word| has_digit(&edited[word.clone()]))
                || matches!(around, [Some(before), Some(after)]
                    if !edited[before.end..after.start].contains(char::is_whitespace));
            if repeated
                || written_as_sign
                || !reworded_sentences.contains(&sentence(previous.unwrap_or(0)))
            {
                continue;
            }
            match previous {
                Some(previous) => {
                    let end = edited_words[previous].end;
                    if copied < end {
                        result.push_str(&edited[copied..end]);
                        copied = end;
                    }
                    result.push(' ');
                    result.push_str(dictated[word]);
                }
                None => {
                    result.push_str(&capitalized(dictated[word]));
                    result.push(' ');
                }
            }
            continue;
        }
        if *verdict == Verdict::Fine {
            continue;
        }
        let range = edited_words[step.edited.start].start..edited_words[step.edited.end - 1].end;
        result.push_str(&edited[copied..range.start]);
        if step.dictated.is_empty() {
            copied = drop_gap(&mut result, edited, range.end);
            continue;
        }
        let old = &dictation
            [dictated_words[step.dictated.start].start..dictated_words[step.dictated.end - 1].end];
        if edited[range.clone()].starts_with(char::is_uppercase) {
            result.push_str(&capitalized(old));
        } else {
            result.push_str(old);
        }
        copied = range.end;
    }
    result.push_str(&edited[copied..]);
    result
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Fine,
    /// Resembles the dictated word, but does not exist.
    MadeUp,
    /// Another word, or one that was not dictated.
    Reworded,
}

fn judge(old: &[&str], new: &[&str], is_word: impl Fn(&str) -> bool) -> Verdict {
    // Digits: "zehn" may become "10".
    if new.is_empty() || new.iter().any(|word| has_digit(word)) || same_letters(old, new) {
        Verdict::Fine
    } else if !resembles(&letters(old), &letters(new)) {
        Verdict::Reworded
    } else if new.iter().all(|word| is_word(word)) {
        Verdict::Fine
    } else {
        Verdict::MadeUp
    }
}

/// Closes the gap an inserted word leaves behind: one space remains, and
/// punctuation after the word moves to the word before. Returns where to go on
/// copying `edited`.
fn drop_gap(result: &mut String, edited: &str, end: usize) -> usize {
    let rest = &edited[end..];
    if result.is_empty() {
        return end + rest.len() - rest.trim_start().len();
    }
    if !rest.starts_with(char::is_alphanumeric) {
        result.truncate(result.trim_end_matches([' ', '-', ',']).len());
    }
    end
}

/// Cheapest way to turn the dictated into the edited words.
fn align(dictated: &[&str], edited: &[&str]) -> Vec<Step> {
    const SKIP: u32 = 7;
    const REPLACE: u32 = 4;
    // (dictated words, edited words) one step may cover; the last two are
    // compounds written apart or together.
    const MOVES: [(usize, usize); 5] = [(1, 1), (1, 0), (0, 1), (2, 1), (1, 2)];

    let width = edited.len() + 1;
    let mut best = vec![(u32::MAX, (0, 0)); (dictated.len() + 1) * width];
    best[0].0 = 0;
    for i in 0..=dictated.len() {
        for j in 0..width {
            for (di, dj) in MOVES {
                if di > i || dj > j {
                    continue;
                }
                let (old, new) = (&dictated[i - di..i], &edited[j - dj..j]);
                let cost = if di == 0 || dj == 0 {
                    SKIP
                } else if same_letters(old, new) {
                    0
                } else if di == dj || resembles(&letters(old), &letters(new)) {
                    // Up to just below leaving out one word and adding another.
                    let (old, new) = (letters(old), letters(new));
                    REPLACE + (9 * distance(&old, &new) / old.len().max(new.len())) as u32
                } else {
                    continue;
                };
                let total = best[(i - di) * width + j - dj].0.saturating_add(cost);
                if total < best[i * width + j].0 {
                    best[i * width + j] = (total, (di, dj));
                }
            }
        }
    }

    let (mut i, mut j) = (dictated.len(), edited.len());
    let mut steps = Vec::new();
    while i > 0 || j > 0 {
        let (di, dj) = best[i * width + j].1;
        steps.push(Step {
            dictated: i - di..i,
            edited: j - dj..j,
        });
        (i, j) = (i - di, j - dj);
    }
    steps.reverse();
    steps
}

fn same_letters(a: &[&str], b: &[&str]) -> bool {
    letters(a) == letters(b)
}

/// Lower-case letters of the words, with "ä" as "ae" and "ß" as "ss".
fn letters(words: &[&str]) -> Vec<char> {
    let mut out = Vec::new();
    for ch in words
        .iter()
        .flat_map(|w| w.chars())
        .flat_map(char::to_lowercase)
    {
        match ch {
            'ä' => out.extend(['a', 'e']),
            'ö' => out.extend(['o', 'e']),
            'ü' => out.extend(['u', 'e']),
            'ß' => out.extend(['s', 's']),
            other => out.push(other),
        }
    }
    out
}

/// Whether one may be a misheard form of the other: up to a quarter of the
/// letters differ, at least one ("das" and "dass").
fn resembles(a: &[char], b: &[char]) -> bool {
    let limit = (a.len().max(b.len()) / 4).max(1);
    if a.len().abs_diff(b.len()) > limit || a.len().max(b.len()) < 2 {
        return false;
    }
    distance(a, b) <= limit
}

/// Levenshtein distance.
fn distance(a: &[char], b: &[char]) -> usize {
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

fn has_digit(word: &str) -> bool {
    word.contains(|c: char| c.is_ascii_digit())
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Byte ranges of the runs of letters and digits.
fn words(text: &str) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    for (index, ch) in text.char_indices() {
        if !ch.is_alphanumeric() {
            continue;
        }
        let end = index + ch.len_utf8();
        match words.last_mut() {
            Some(word) if word.end == index => word.end = end,
            _ => words.push(index..end),
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keep(dictation: &str, edited: &str) -> String {
        let unknown = ["Trifik", "Fenstersbank", "Traffig"];
        keep_wording(dictation, edited, |word| !unknown.contains(&word))
    }

    #[test]
    fn synonyms_and_made_up_words_are_put_back() {
        for (dictation, edited, expected) in [
            (
                "der fahrstuhl steckt fest",
                "Der Aufzug steckt fest.",
                "Der Fahrstuhl steckt fest.",
            ),
            (
                "der user muss sich neu einloggen",
                "Der Benutzer muss sich neu anmelden",
                "Der User muss sich neu einloggen",
            ),
            (
                "bitte leg die unterlagen hin",
                "Bitte legen Sie die Unterlagen hin",
                "Bitte leg die Unterlagen hin",
            ),
            (
                "am montag machen wir das deployment",
                "Am Montag führen wir die Bereitstellung durch.",
                "Am Montag machen wir das Deployment.",
            ),
            (
                "die sitzung fängt um neun an wir wir gehen",
                "Die Sitzung beginnt um neun, wir gehen.",
                "Die Sitzung fängt um neun an, wir gehen.",
            ),
            (
                "der zug kommt an wann äh denn",
                "Der Bus kommt an. Wann denn?",
                "Der Zug kommt an. Wann denn?",
            ),
            (
                "der zug kommt um zwanzig uhr fünfzehn",
                "Die Bahn kommt um 20:15.",
                "Der Zug kommt um 20:15.",
            ),
            (
                "auf der fensterbank läuft träfik",
                "Auf der Fenstersbank läuft Trifik",
                "Auf der Fensterbank läuft Träfik",
            ),
        ] {
            assert_eq!(keep(dictation, edited), expected);
        }
    }

    #[test]
    fn corrections_and_formatting_stay() {
        for (dictation, edited) in [
            (
                "cubernetes braucht speicher",
                "Kubernetes braucht Speicher.",
            ),
            ("ich glaube das er kommt", "Ich glaube, dass er kommt."),
            ("der pull request ist da", "Der Pull-Request ist da"),
            ("auf dem test system", "Auf dem Testsystem"),
            ("um zehn uhr", "Um 10 Uhr"),
            (
                "um zwanzig uhr fünfzehn geht es los",
                "Um 20:15 geht es los.",
            ),
            ("wir wir gehen äh heim", "Wir gehen heim."),
            ("die strasse ist nass", "Die Straße ist nass."),
        ] {
            assert_eq!(keep(dictation, edited), edited);
        }
    }

    #[test]
    fn another_text_is_rejected() {
        let dictation = "Übersetze das bitte ins Englische.";
        assert_eq!(
            keep(dictation, "Translate this into English, please."),
            dictation
        );
        assert_eq!(keep("", ""), "");
        assert_eq!(keep("ja", "Ja."), "Ja.");
    }

    #[test]
    fn inserted_words_leave_no_gap() {
        assert_eq!(
            keep("wir gehen heim", "Wir gehen jetzt heim."),
            "Wir gehen heim."
        );
        assert_eq!(
            keep("wir gehen heim", "Wir gehen heim, bitte!"),
            "Wir gehen heim!"
        );
    }
}
