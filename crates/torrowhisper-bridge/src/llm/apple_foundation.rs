//! Apple's system-managed on-device language model.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use super::LlmProvider;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use super::build_system_prompt;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use super::context_budget::{self, Chunk};

pub(crate) struct AppleFoundationProvider {
    /// The "Default language" setting, such as `de` or `auto`.
    #[cfg_attr(
        not(all(target_os = "macos", target_arch = "aarch64")),
        allow(dead_code)
    )]
    pub(crate) default_language: String,
}

pub(crate) fn is_available() -> bool {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        foundation_models::SystemLanguageModel::is_available()
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        false
    }
}

pub(crate) fn availability_detail() -> String {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        if is_available() {
            "Provided by macOS · ready".to_owned()
        } else {
            format!(
                "Provided by macOS · unavailable ({:?})",
                foundation_models::SystemLanguageModel::availability()
            )
        }
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        "Requires Apple Silicon, macOS 26, and Apple Intelligence".to_owned()
    }
}

impl LlmProvider for AppleFoundationProvider {
    fn generate(
        &self,
        role_prompt: &str,
        user_text: &str,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Post-processing was cancelled.".to_owned());
        }

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            if !is_available() {
                return Err(format!(
                    "Apple Foundation Models is unavailable: {:?}",
                    foundation_models::SystemLanguageModel::availability()
                ));
            }
            let language = dictated_language(user_text, &self.default_language);
            let instructions = edit_instructions(role_prompt, language);
            // Only this profile is known to leave the wording alone.
            let keeps_wording =
                role_prompt.trim() == torrowhisper_core::ProcessingMode::cleanup().prompt;
            let chunks = plan_chunks(&instructions, user_text);
            if chunks.len() > 1 {
                log::info!(
                    "Apple Foundation Models: dictation exceeds the context window, post-processing it in {} parts",
                    chunks.len()
                );
            }
            let mut output = String::new();
            for chunk in chunks {
                if cancelled.load(Ordering::Relaxed) {
                    return Err("Post-processing was cancelled.".to_owned());
                }
                if chunk.fits {
                    let edited = edit_chunk(&instructions, &chunk.text)?;
                    if keeps_wording {
                        output.push_str(&super::wording::keep_wording(
                            &chunk.text,
                            &edited,
                            |word| is_word(word, language),
                        ));
                    } else {
                        output.push_str(&edited);
                    }
                } else {
                    log::warn!(
                        "Apple Foundation Models: a single sentence of {} characters exceeds the context window and is kept unedited",
                        chunk.text.chars().count()
                    );
                    output.push_str(&chunk.text);
                }
                output.push_str(&chunk.separator);
            }
            if cancelled.load(Ordering::Relaxed) {
                return Err("Post-processing was cancelled.".to_owned());
            }
            Ok(output.trim_end().to_owned())
        }

        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            let _ = (role_prompt, user_text);
            Err(
                "Apple Foundation Models requires Apple Silicon, macOS 26, and Apple Intelligence."
                    .to_owned(),
            )
        }
    }

    fn chat(
        &self,
        system_prompt: &str,
        user_text: &str,
        _session_key: Option<&str>,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Generation was cancelled.".to_owned());
        }

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            if !is_available() {
                return Err("Apple Foundation Models is unavailable.".to_owned());
            }
            let session = foundation_models::LanguageModelSession::with_instructions(system_prompt)
                .map_err(|err| {
                    format!("Apple Foundation Models session could not be created: {err}")
                })?;
            session
                .respond(user_text)
                .map_err(|err| format!("Apple Foundation Models failed: {err}"))
        }

        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            let _ = (system_prompt, user_text);
            Err(
                "Apple Foundation Models requires Apple Silicon, macOS 26, and Apple Intelligence."
                    .to_owned(),
            )
        }
    }
}

/// Instructions for post-processing with Apple's model.
///
/// With the shared [`build_system_prompt`] this model often translates short
/// dictations into English (#137). Asking it to keep the language barely helps,
/// naming the language does. The profile has to come first, without a frame:
/// otherwise profiles that ask for a translation are ignored for some target
/// languages. Measure changes with the `output_language_*` tests below.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn edit_instructions(role_prompt: &str, language: Option<Language>) -> String {
    let role = match role_prompt.trim() {
        "" => build_system_prompt(""),
        role => role.to_owned(),
    };
    let mut instructions = format!(
        "{role}\n\nReturn only the final text — no explanations or meta comments. Unless told otherwise, start sentences with a capital letter."
    );
    if let Some((_, name)) = language {
        instructions.push_str(&format!("\n\nThe dictated text is in {name}."));
    }
    instructions
}

/// Code and English name of a language.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
type Language = (&'static str, &'static str);

/// The languages the model supports.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const LANGUAGES: [Language; 16] = [
    ("da", "Danish"),
    ("de", "German"),
    ("en", "English"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("nb", "Norwegian"),
    ("nl", "Dutch"),
    ("pt", "Portuguese"),
    ("sv", "Swedish"),
    ("tr", "Turkish"),
    ("vi", "Vietnamese"),
    ("zh-Hans", "Simplified Chinese"),
    ("zh-Hant", "Traditional Chinese"),
];

/// The language the text is written in. Where that is unclear, as for single
/// words, the default language from the settings, if one is chosen. The text
/// comes first because Parakeet transcribes other languages than the chosen one
/// too, and naming a wrong language makes the model translate into it.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn dictated_language(text: &str, default_language: &str) -> Option<Language> {
    use objc2_foundation::NSString;
    use objc2_natural_language::NLLanguageRecognizer;

    const MIN_CONFIDENCE: f64 = 0.5;
    // Higher, because "ja" passes for Finnish with 0.59.
    const MIN_CONFIDENCE_UNSUPPORTED: f64 = 0.9;

    // SAFETY: plain Objective-C calls on an object that stays on this thread.
    let hypotheses = unsafe {
        let recognizer = NLLanguageRecognizer::new();
        recognizer.processString(&NSString::from_str(text));
        recognizer.languageHypothesesWithMaximum(1)
    };
    let (languages, confidences) = hypotheses.to_vecs();
    let known = |code: &str| LANGUAGES.into_iter().find(|(known, _)| *known == code);
    if let (Some(code), Some(confidence)) = (languages.first(), confidences.first()) {
        let language = known(&code.to_string());
        let needed = match language {
            Some(_) => MIN_CONFIDENCE,
            None => MIN_CONFIDENCE_UNSUPPORTED,
        };
        if confidence.as_f64() >= needed {
            return language;
        }
    }
    known(default_language.trim())
}

/// Whether the macOS spell checker knows the word, in the language of the
/// dictation or in English, which technical terms often are.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn is_word(word: &str, language: Option<Language>) -> bool {
    use objc2_app_kit::NSSpellChecker;
    use objc2_foundation::NSString;

    let checker = NSSpellChecker::sharedSpellChecker();
    let word = NSString::from_str(word);
    [language.map(|(code, _)| code), Some("en")]
        .into_iter()
        .flatten()
        .any(|code| {
            // SAFETY: a null word count is allowed.
            let misspelled = unsafe {
                checker
                    .checkSpellingOfString_startingAt_language_wrap_inSpellDocumentWithTag_wordCount(
                        &word,
                        0,
                        Some(&NSString::from_str(code)),
                        false,
                        0,
                        std::ptr::null_mut(),
                    )
            };
            misspelled.length == 0
        })
}

/// Wraps one piece of the dictation in the editing prompt. "Edit the text"
/// instead of "apply the instructions" makes the model ignore profiles that ask
/// for more than corrections, such as writing an email.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn edit_prompt(text: &str) -> String {
    format!(
        "Apply the instructions to the dictated text below. Preserve its meaning, facts, numbers, names, URLs, and code exactly. Return only the final text.\n\n<dictated_text>\n{text}\n</dictated_text>"
    )
}

/// Post-processes one chunk in a fresh session, so earlier chunks never
/// occupy the context window of later ones.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn edit_chunk(instructions: &str, text: &str) -> Result<String, String> {
    let session = foundation_models::LanguageModelSession::with_instructions(instructions)
        .map_err(|err| format!("Apple Foundation Models session could not be created: {err}"))?;
    session
        .respond(&edit_prompt(text))
        .map(|output| output.trim().to_owned())
        .map_err(|err| format!("Apple Foundation Models failed: {err}"))
}

/// Splits the dictation so every request fits the model's context window.
///
/// Budget per chunk: context size minus instructions and the prompt frame,
/// halved to leave the same room again for the answer. Falls back to a single
/// request when macOS reports no context size (before 26.4) or cannot count
/// tokens — the pre-0.11 behavior.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn plan_chunks(instructions: &str, user_text: &str) -> Vec<Chunk> {
    let whole = || {
        vec![Chunk {
            text: user_text.trim_end().to_owned(),
            separator: String::new(),
            fits: true,
        }]
    };
    let context = foundation_models::SystemLanguageModel::context_size();
    if context == 0 {
        return whole();
    }
    let count = |text: &str| -> Option<usize> {
        pollster::block_on(foundation_models::SystemLanguageModel::token_count(text)).ok()
    };
    let (Some(instruction_tokens), Some(frame_tokens)) =
        (count(instructions), count(&edit_prompt("")))
    else {
        return whole();
    };
    let budget = context.saturating_sub(instruction_tokens + frame_tokens) / 2;
    if budget == 0 {
        return whole();
    }
    context_budget::split_to_fit(user_text, budget, count).unwrap_or_else(whole)
}

#[cfg(all(test, target_os = "macos", target_arch = "aarch64"))]
mod tests {
    use super::*;

    fn provider() -> AppleFoundationProvider {
        AppleFoundationProvider {
            default_language: "auto".to_owned(),
        }
    }

    /// Needs Apple Intelligence on this Mac, so it only runs on request:
    /// `cargo test -p torrowhisper-bridge apple_foundation -- --ignored --nocapture`
    #[test]
    #[ignore = "requires Apple Intelligence on the host"]
    fn long_dictation_is_split_and_short_one_is_edited() {
        if !is_available() {
            eprintln!("Apple Foundation Models unavailable, skipping");
            return;
        }
        let context = foundation_models::SystemLanguageModel::context_size();
        eprintln!("context size: {context}");
        let instructions = build_system_prompt("Fix punctuation and capitalization.");
        let sentence = "das ist ein ziemlich langer diktierter satz ohne satzzeichen der immer weiter geht und kein ende findet. ";
        let long = sentence.repeat(600);
        let chunks = plan_chunks(&instructions, &long);
        eprintln!(
            "long dictation: {} characters, {} chunks",
            long.len(),
            chunks.len()
        );
        if context > 0 {
            assert!(
                chunks.len() > 1,
                "a dictation far beyond the context must be split"
            );
        }

        let edited = provider()
            .generate(
                "Fix punctuation and capitalization.",
                "hallo zusammen wie geht es euch heute",
                &Arc::new(AtomicBool::new(false)),
            )
            .expect("short dictation is edited");
        eprintln!("edited: {edited}");
        assert!(!edited.is_empty());
    }

    /// End to end: a dictation just over the context window is edited in
    /// parts and comes back complete. Takes about a minute.
    #[test]
    #[ignore = "requires Apple Intelligence on the host"]
    fn dictation_over_the_context_window_is_edited_completely() {
        if !is_available() {
            eprintln!("Apple Foundation Models unavailable, skipping");
            return;
        }
        // Distinct, numbered sentences: identical ones get merged by the
        // model, which would say nothing about the split.
        let dictation: String = (1..=160)
            .map(|n| format!("punkt {n} auf der liste ist erledigt und kann abgehakt werden. "))
            .collect();
        let instructions = build_system_prompt("Fix punctuation and capitalization.");
        let parts = plan_chunks(&instructions, &dictation).len();
        let edited = provider()
            .generate(
                "Fix punctuation and capitalization.",
                &dictation,
                &Arc::new(AtomicBool::new(false)),
            )
            .expect("long dictation is edited instead of failing");
        let kept = (1..=160)
            .filter(|n| edited.contains(&format!(" {n} ")))
            .count();
        eprintln!(
            "parts: {parts}, numbered sentences kept: {kept}/160, chars in/out: {}/{}",
            dictation.len(),
            edited.len()
        );
        assert!(parts > 1, "the dictation must exceed one context window");
        assert!(kept >= 150, "the edited text must stay complete");
    }

    #[test]
    fn instructions_name_the_language_after_the_profile() {
        let known = edit_instructions(" Fix it.\n", Some(("de", "German")));
        assert!(known.starts_with("Fix it.\n\n"));
        assert!(known.ends_with("The dictated text is in German."));

        let unknown = edit_instructions("", None);
        assert!(unknown.starts_with("You edit dictated text"));
        assert!(!unknown.contains("The dictated text is in"));
    }

    #[test]
    fn language_comes_from_the_text_then_from_the_setting() {
        let name = |text, default| dictated_language(text, default).map(|(_, name)| name);
        for (text, language) in [
            ("der trafo im keller brummt laut", Some("German")),
            ("push den branch und merge den pull request", Some("German")),
            ("when does the next bus leave", Some("English")),
            ("le train part à huit heures et demie", Some("French")),
            ("pociąg odjeżdża o ósmej rano", None),
        ] {
            assert_eq!(name(text, "auto"), language, "{text}");
            assert_eq!(name(text, "nl"), language, "{text}");
        }
        for text in ["ja", "Kubernetes", ""] {
            assert_eq!(name(text, "auto"), None, "{text}");
            assert_eq!(name(text, "de"), Some("German"), "{text}");
            assert_eq!(name(text, "pl"), None, "{text}");
        }
    }

    #[test]
    fn spell_checker_tells_words_from_made_up_ones() {
        let german = Some(("de", "German"));
        for (word, known) in [
            ("Fensterbank", true),
            ("Fenstersbank", false),
            ("Trifik", false),
            ("Backlog", true),
        ] {
            assert_eq!(is_word(word, german), known, "{word}");
        }
    }

    /// (profile prompt, dictation, expected language of the output)
    type LanguageCase<'a> = (&'a str, &'a str, &'static str);

    /// Runs every case `TORROWHISPER_TEST_REPEAT` times (default 1), prints
    /// each output and the counts: wrong language, lower-case start, wording
    /// changed (not counting the wrong language). The language check is an approximation, so read the outputs.
    fn measure_output_language(set: &str, cases: &[LanguageCase]) {
        if !is_available() {
            return eprintln!("Apple Foundation Models unavailable, skipping");
        }
        let repeat = std::env::var("TORROWHISPER_TEST_REPEAT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(1);
        let letters = |text: &str| -> String {
            text.to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect()
        };
        let (mut total, mut wrong, mut lower, mut changed) = (0, 0, 0, 0);
        for (role, text, expected) in cases {
            for _ in 0..repeat {
                let out = provider()
                    .generate(role, text, &Arc::new(AtomicBool::new(false)))
                    .expect("the model answers");
                let is_wrong =
                    dictated_language(&out, "auto").is_some_and(|(_, found)| found != *expected);
                total += 1;
                wrong += usize::from(is_wrong);
                lower += usize::from(out.starts_with(char::is_lowercase));
                changed += usize::from(!is_wrong && letters(&out) != letters(text));
                let mark = if is_wrong { "WRONG" } else { "ok" };
                eprintln!("  {set} | {mark} | {text} | {out}");
            }
        }
        eprintln!(
            "RESULT {set}: {total} outputs, wrong language {wrong}, lower-case start {lower}, wording changed {changed}"
        );
        assert!(
            wrong * 50 <= total,
            "{wrong} of {total} outputs changed the language"
        );
    }

    /// Dictations with the default profile. The outputs are in `language`.
    fn measure_cleanup(set: &str, language: &'static str, dictations: &[&str]) {
        let role = torrowhisper_core::ProcessingMode::cleanup().prompt;
        let cases: Vec<LanguageCase> = dictations
            .iter()
            .map(|text| (role.as_str(), *text, language))
            .collect();
        measure_output_language(set, &cases);
    }

    // `TORROWHISPER_TEST_REPEAT=12 cargo test -p torrowhisper-bridge output_language -- --ignored --nocapture`

    /// The dictations from #137; also used to choose the wording.
    #[test]
    #[ignore = "requires Apple Intelligence on the host"]
    fn output_language_german_tuned() {
        measure_cleanup(
            "German, tuned",
            "German",
            &[
                "träfik läuft im container",
                "wir haben träfik vor den kubernetis cluster gestellt",
                "Traefik und Kubernetes laufen beide wieder",
                "ich diktiere das gerade mit toro whisper",
                "morgen um zehn treffen wir uns im büro",
                "der traffic auf der website ist gestiegen",
                "die herde steht auf der weide hinter dem haus",
                "kannst du mir bitte die rechnung nochmal schicken",
                "auf dem server läuft jetzt traefig",
                "cubernetes braucht mehr speicher",
                "older greek design hat vorhin angerufen",
                "Herdr zeigt drei neue meldungen",
                "herr schneider ist heute nicht im haus",
                "das herz schlägt beim sport schneller",
                "der trafo im keller brummt laut",
                "wann fährt der nächste bus zum bahnhof",
            ],
        );
    }

    /// Short, mixed and longer dictations, also used to choose the wording.
    #[test]
    #[ignore = "requires Apple Intelligence on the host"]
    fn output_language_german_tuned_mixed() {
        measure_cleanup(
            "German, tuned, mixed",
            "German",
            &[
                "der fahrstuhl steckt schon wieder zwischen zwei etagen fest",
                "hast du an die konzertkarten gedacht",
                "wir sehen uns nächste woche",
                "die katze schläft auf der warmen fensterbank",
                "stell bitte die mülltonnen an die straße",
                "das brot vom bäcker nebenan schmeckt am besten",
                "warum brennt im flur noch licht",
                "mein bruder zieht im märz nach leipzig",
                "der zahnarzt hat den termin um eine woche verlegt",
                "im garten blühen die ersten tulpen",
                "das dashboard lädt langsam seit wir das caching abgeschaltet haben",
                "schick mir mal den link zum repository",
                "wir sollten den newsletter vor dem launch noch einmal testen",
                "die session läuft nach zehn minuten ab und der user muss sich neu einloggen",
                "am wochenende haben wir den keller aufgeräumt dabei sind alte fotos aufgetaucht die oma sofort haben wollte jetzt müssen wir nur noch die regale zum wertstoffhof bringen",
                "im sprint planning haben wir drei stories geschätzt die suche ist am größten deshalb fangen wir damit an und das reporting verschieben wir in den nächsten sprint",
            ],
        );
    }

    /// Not used to choose the wording: short, mixed and longer dictations.
    #[test]
    #[ignore = "requires Apple Intelligence on the host"]
    fn output_language_german_held_out() {
        measure_cleanup(
            "German, held out",
            "German",
            &[
                "der rasenmäher springt nicht mehr an",
                "ich habe gestern zwei stunden im stau gestanden",
                "kannst du morgen die kinder von der schule abholen",
                "die waschmaschine ist fertig du kannst sie ausräumen",
                "bitte sag dem hausmeister wegen der heizung bescheid",
                "das paket liegt beim nachbarn",
                "wieso geht der fernseher nicht an",
                "die sitzung fängt um halb neun an",
                "unser vermieter will die miete erhöhen",
                "nimm bitte noch milch und butter mit",
                "der login klappt nicht weil das token abgelaufen ist",
                "ich teste den bugfix heute abend und mache morgen den code review",
                "im meeting ging es nur um das budget und die roadmap",
                "wir brauchen für die landingpage noch einen besseren claim und ein paar screenshots",
                "mein auto ist seit montag in der werkstatt die bremsen waren hin und jetzt haben sie auch noch einen riss im auspuff gefunden das wird bestimmt teuer",
                "ich fasse kurz zusammen das angebot geht heute raus der kunde meldet sich bis freitag und wenn er zusagt starten wir gleich im januar mit dem ersten workshop",
            ],
        );
    }

    /// Not used to choose the wording.
    #[test]
    #[ignore = "requires Apple Intelligence on the host"]
    fn output_language_english_held_out() {
        measure_cleanup(
            "English, held out",
            "English",
            &[
                "the printer on the second floor is out of paper",
                "where did you put the key for the shed",
                "i will call you back later",
                "the dog has been barking all morning",
                "the concert was cancelled because of the rain",
                "we still have to move the backend to the new api",
                "please send the documents to mister schneider in hamburg",
                "yesterday we took the kids to the zoo and saw the new elephants then we had some ice cream and on the way home both of them fell asleep in the car",
            ],
        );
    }

    /// Profiles that rewrite the text still do so, in the language of the
    /// dictation. Whether the rewriting is right has to be read.
    #[test]
    #[ignore = "requires Apple Intelligence on the host"]
    fn output_language_rewriting_profiles() {
        let email = "besprechung mit herrn krause auf montag verlegen weil der raum belegt ist";
        measure_output_language(
            "rewriting profiles",
            &[
                ("Write an email from the dictated notes.", email, "German"),
                ("Schreibe aus dem Diktat eine E-Mail.", email, "German"),
                (
                    "Turn the dictation into bullet points.",
                    "wir müssen die fenster putzen den rasen mähen und das auto waschen",
                    "German",
                ),
                (
                    "Rewrite the dictated text in a polite, professional tone.",
                    "das ergebnis ist schlecht mach das bitte nochmal",
                    "German",
                ),
                (
                    "Schreibe alles klein.",
                    "Der Zug nach München hat Verspätung.",
                    "German",
                ),
            ],
        );
    }

    /// Profiles that ask for another language keep translating, and dictations
    /// in further languages stay as they are.
    #[test]
    #[ignore = "requires Apple Intelligence on the host"]
    fn output_language_translation_and_others() {
        let cleanup = torrowhisper_core::ProcessingMode::cleanup().prompt;
        let german = "der drucker im zweiten stock hat kein papier mehr";
        let english = "the dog has been barking all morning";
        measure_output_language(
            "translation profiles",
            &[
                ("Translate the text into English.", german, "English"),
                ("Übersetze den Text ins Englische.", german, "English"),
                ("Write the final text in English.", german, "English"),
                ("Translate into French.", german, "French"),
                ("Übersetze ins Spanische.", german, "Spanish"),
                ("Übersetze ins Deutsche.", english, "German"),
                ("Translate the text into German.", english, "German"),
                ("Translate into Italian.", english, "Italian"),
            ],
        );
        measure_output_language(
            "other languages",
            &[
                (&cleanup, "le facteur est passé ce matin", "French"),
                (&cleanup, "les enfants jouent dans le jardin", "French"),
                (&cleanup, "la tienda abre a las nueve", "Spanish"),
                (&cleanup, "de kat slaapt op de vensterbank", "Dutch"),
                (&cleanup, "il concerto è stato annullato", "Italian"),
            ],
        );
    }
}
