//! The CP-Desktop assistant: Siri-like in shape, deliberately small.
//!
//! 1. Every request is first parsed **on device** (`parse_intent`): apps, time,
//!    calendar, volume, lock, settings all run instantly and offline.
//! 2. Only a real question reaches a model. [`ModelRouter`] picks one from the
//!    question itself: code, reasoning, or a fast chat model.
//! 3. Answers are clamped to three lines by default, as asked; "approfondisci",
//!    "spiegami meglio", "explain more" waive the limit.
//!
//! Free by default: a local Ollama when it answers, otherwise OpenRouter's free
//! models with a key the user pastes in the settings (never shipped here).

use crate::config::AssistantConfig;
use crate::i18n::{tr, Lang};
use serde_json::Value;

/// What the user asked for, decided without the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Time,
    Date,
    OpenApp(String),
    AddEvent(String),
    AddReminder(String),
    Volume(u8),
    Mute(bool),
    Lock,
    Screensaver,
    Settings(String),
    Search(String),
    Question(String),
}

const APP_HINTS: [&str; 12] = [
    "firefox",
    "terminale",
    "terminal",
    "calendario",
    "calendar",
    "impostazioni",
    "settings",
    "file",
    "files",
    "editor",
    "code",
    "vetro",
];

fn contains_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

/// Whole-word tokens, punctuation stripped: "sblocca" is not "blocca" and
/// "commute" is not "mute".
fn tokens(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|token| !token.is_empty())
        .collect()
}

fn has_word(text: &str, words: &[&str]) -> bool {
    tokens(text).iter().any(|token| words.contains(token))
}

fn has_phrase(text: &str, phrases: &[&str]) -> bool {
    let words = tokens(text);
    phrases.iter().any(|phrase| {
        let needle: Vec<&str> = phrase.split_whitespace().collect();
        !needle.is_empty()
            && words
                .windows(needle.len())
                .any(|window| window == needle.as_slice())
    })
}

/// Parse a request in Italian or English. Anything that is not an action is a
/// question for the model.
pub fn parse_intent(text: &str, lang: Lang) -> Intent {
    let lower = text.trim().to_lowercase();
    let _ = lang;
    if lower.is_empty() {
        return Intent::Question(String::new());
    }

    if has_phrase(&lower, &["che ore", "che ora", "what time"]) {
        return Intent::Time;
    }
    if has_phrase(&lower, &["che giorno", "che data", "what day", "what date"]) {
        return Intent::Date;
    }
    // "sblocca"/"unlock" contain the lock words as substrings but mean the
    // opposite; whole-word matching plus an explicit negation check keeps
    // them from locking the screen.
    let negated = has_word(
        &lower,
        &[
            "sblocca",
            "sbloccare",
            "unlock",
            "non",
            "not",
            "never",
            "don't",
            "dont",
        ],
    );
    if !negated
        && has_word(&lower, &["blocca", "bloccare", "lock"])
        && lower.split_whitespace().count() <= 4
    {
        return Intent::Lock;
    }
    if has_word(&lower, &["salvaschermo", "screensaver"]) && lower.split_whitespace().count() <= 3 {
        return Intent::Screensaver;
    }

    // "apri firefox" / "open firefox"
    for opener in ["apri ", "aprimi ", "avvia ", "open ", "launch "] {
        if let Some(rest) = lower.strip_prefix(opener) {
            let rest = rest.trim();
            if rest.starts_with("impostazioni") || rest.starts_with("settings") {
                let page = if rest.contains("gest") {
                    "gestures"
                } else if rest.contains("aspett") || rest.contains("appearance") {
                    "personalization"
                } else {
                    "system"
                };
                return Intent::Settings(page.to_string());
            }
            if rest.contains("calendario") || rest.contains("calendar") {
                return Intent::Search("calendar".into());
            }
            if rest.contains("cerca") || rest.contains("search") {
                return Intent::Search(
                    rest.replace("cerca", "")
                        .replace("search", "")
                        .trim()
                        .to_string(),
                );
            }
            // "apri la finestra" is not an app launch.
            let generic = [
                "la finestra",
                "il finestra",
                "the window",
                "la porta",
                "the door",
            ];
            if generic.iter().any(|noun| rest.starts_with(noun)) {
                return Intent::Question(text.trim().to_string());
            }
            if APP_HINTS.iter().any(|hint| rest.starts_with(hint)) || rest.len() > 2 {
                return Intent::OpenApp(rest.to_string());
            }
        }
    }

    // Calendar: "aggiungi domani 15:00 dentista", "add tomorrow 9:00 standup".
    for adder in ["aggiungi ", "add ", "ricordami ", "remind me "] {
        if let Some(rest) = lower.strip_prefix(adder) {
            let rest = rest.trim();
            if rest.is_empty() {
                break;
            }
            // "add 2 and 2" is arithmetic, not a reminder.
            let arithmetic = rest.chars().next().is_some_and(|c| c.is_ascii_digit())
                && (has_word(rest, &["and", "e", "più", "plus"]) || rest.contains('+'))
                && !looks_like_time(rest)
                && !looks_like_date(rest);
            if arithmetic {
                return Intent::Question(text.trim().to_string());
            }
            if adder.starts_with("ricordami") || adder.starts_with("remind") {
                return Intent::AddReminder(rest.to_string());
            }
            if looks_like_time(rest) || looks_like_date(rest) {
                return Intent::AddEvent(rest.to_string());
            }
            return Intent::AddReminder(rest.to_string());
        }
    }

    // Volume: only an imperative about the *system* volume. "qual è il
    // volume di un cubo di 3 cm" is a maths question, not Volume(3).
    if has_word(&lower, &["volume"]) {
        let question = has_word(
            &lower,
            &[
                "qual", "quale", "quanto", "what", "how", "cubo", "cube", "cilindro", "sfera",
            ],
        );
        if !question {
            let words = tokens(&lower);
            let number_after_volume =
                words
                    .iter()
                    .position(|word| *word == "volume")
                    .and_then(|at| {
                        words[at + 1..]
                            .iter()
                            .find(|word| word.chars().all(|c| c.is_ascii_digit()))
                            .and_then(|word| word.parse::<u32>().ok())
                    });
            let imperative = has_word(
                &lower,
                &[
                    "imposta", "setta", "metti", "set", "alza", "abbassa", "raise", "lower",
                ],
            ) || words.first() == Some(&"volume");
            if imperative {
                if let Some(number) = number_after_volume.or_else(|| first_number(&lower)) {
                    return Intent::Volume(number.min(100) as u8);
                }
            }
            if has_word(&lower, &["alza", "raise"])
                || has_phrase(&lower, &["volume su", "volume up"])
            {
                return Intent::Volume(75);
            }
            if has_word(&lower, &["abbassa", "lower"])
                || has_phrase(&lower, &["volume giù", "volume down"])
            {
                return Intent::Volume(25);
            }
        }
    }
    if has_word(&lower, &["smuta", "unmute", "riattiva"]) {
        return Intent::Mute(false);
    }
    if has_word(&lower, &["muto", "mute", "silenzia", "silenzioso", "zitto"]) {
        return Intent::Mute(true);
    }

    Intent::Question(text.trim().to_string())
}

fn first_number(text: &str) -> Option<u32> {
    let digits: String = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn looks_like_time(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
        && (text.contains(':')
            || contains_any(
                text,
                &["domani", "tomorrow", "oggi", "today", "lunedì", "monday"],
            ))
}

fn looks_like_date(text: &str) -> bool {
    contains_any(
        text,
        &[
            "domani",
            "tomorrow",
            "oggi",
            "today",
            "lunedì",
            "monday",
            "martedì",
            "tuesday",
            "mercoledì",
            "wednesday",
            "giovedì",
            "thursday",
            "venerdì",
            "friday",
            "sabato",
            "saturday",
            "domenica",
            "sunday",
            "gennaio",
            "january",
            "prossim",
        ],
    )
}

/// Which kind of model a question wants. The user never picks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelTier {
    /// Short factual questions: the cheapest, fastest model.
    Fast,
    /// Maths, planning, "perché": a reasoning model.
    Reasoning,
    /// Code, shell, errors: a coder model.
    Code,
}

impl ModelTier {
    pub fn label(self) -> &'static str {
        match self {
            ModelTier::Fast => "fast",
            ModelTier::Reasoning => "reasoning",
            ModelTier::Code => "code",
        }
    }
}

pub struct ModelRouter;

impl ModelRouter {
    /// Pick the tier from the question: keywords first, then length.
    pub fn tier(question: &str) -> ModelTier {
        let lower = question.to_lowercase();
        let code_words = [
            "codice",
            "code",
            "rust",
            "python",
            "javascript",
            "bash",
            "shell",
            "errore",
            "error",
            "compila",
            "compiler",
            "funzione",
            "function",
            "regex",
            "git",
            "panic",
            "stack trace",
            "typescript",
            "sql",
        ];
        if code_words.iter().any(|word| lower.contains(word)) {
            return ModelTier::Code;
        }
        let reasoning_words = [
            "perché",
            "perche",
            "why",
            "dimostra",
            "prove",
            "calcola",
            "calculate",
            "confronta",
            "compare",
            "pianifica",
            "plan",
            "spiega",
            "explain",
            "differenza",
            "difference",
        ];
        if reasoning_words.iter().any(|word| lower.contains(word)) {
            return ModelTier::Reasoning;
        }
        if question.len() > 240 {
            return ModelTier::Reasoning;
        }
        ModelTier::Fast
    }

    /// The model for a tier. Free ids on OpenRouter, a small local model on
    /// Ollama; a `model` in the settings overrides all of it.
    pub fn model(tier: ModelTier, cfg: &AssistantConfig, local: bool) -> String {
        if !cfg.model.trim().is_empty() {
            return cfg.model.clone();
        }
        if local {
            return match tier {
                ModelTier::Code => "qwen2.5-coder".to_string(),
                ModelTier::Reasoning => "deepseek-r1:8b".to_string(),
                ModelTier::Fast => "llama3.2".to_string(),
            };
        }
        match tier {
            ModelTier::Fast => "meta-llama/llama-3.1-8b-instruct:free".to_string(),
            ModelTier::Reasoning => "deepseek/deepseek-r1:free".to_string(),
            ModelTier::Code => "qwen/qwen-2.5-coder-32b-instruct:free".to_string(),
        }
    }
}

pub struct Reply {
    pub text: String,
    pub model: String,
    pub tier: ModelTier,
    pub online: bool,
}

/// "approfondisci", "spiegami meglio", "explain more", "more" waive the limit.
pub fn wants_detail(question: &str) -> bool {
    let lower = question.to_lowercase();
    contains_any(
        &lower,
        &[
            "approfondisci",
            "spiegami meglio",
            "spiega meglio",
            "dettagli",
            "elabora",
            "explain more",
            "in detail",
            "go deeper",
            "tell me more",
            "approfondito",
        ],
    )
}

/// Keep at most `lines` non-empty lines, marking the cut.
pub fn clamp_lines(text: &str, lines: u32) -> String {
    let lines = lines.max(1) as usize;
    let trimmed = text.trim();
    let collected: Vec<&str> = trimmed
        .lines()
        .map(|line| line.trim_end())
        .filter(|line| !line.trim().is_empty())
        .collect();
    if collected.len() <= lines {
        return collected.join("\n");
    }
    let mut out = collected[..lines].join("\n");
    // Do not leave a dangling "…" on its own line.
    out.push('…');
    out
}

pub fn system_prompt(max_lines: u32) -> String {
    format!(
        "Sei l'assistente di CP-Desktop. Rispondi nella lingua della domanda, in \
         massimo {max_lines} righe, senza preamboli, senza ripetere la domanda e \
         senza elenchi se non servono. Se la domanda chiede esplicitamente di \
         approfondire, puoi essere più lungo."
    )
}

/// Ask the model. The provider setting is honoured exactly: `ollama` stays
/// local, `openrouter` goes online, `auto` (or empty, the legacy default)
/// prefers Ollama and falls back. Anything else — `none`, `off`, a typo —
/// is an error, never a silent trip to OpenRouter with the user's key.
pub fn ask(cfg: &AssistantConfig, question: &str) -> Result<Reply, String> {
    if !cfg.enabled {
        return Err(tr(Lang::It, "ai.disabled").to_string());
    }
    // Cap the question so a pasted book cannot blow up the request.
    let question: String = question.chars().take(4000).collect();
    let question = question.as_str();
    let tier = ModelRouter::tier(question);
    let detail = wants_detail(question);
    let max_lines = if detail { 12 } else { cfg.max_lines.max(1) };
    let provider = cfg.provider.trim().to_lowercase();
    let (try_local, try_online) = match provider.as_str() {
        "ollama" => (true, false),
        "openrouter" => (false, true),
        "auto" | "" => (true, true),
        other => {
            return Err(format!(
                "provider assistente sconosciuto: {other:?} (usa auto, ollama o openrouter)"
            ))
        }
    };

    if try_local && (provider == "ollama" || ollama_ready(&cfg.ollama_url)) {
        let model = ModelRouter::model(tier, cfg, true);
        match ask_ollama(cfg, &model, question, max_lines) {
            Ok(text) => {
                return Ok(Reply {
                    text,
                    model,
                    tier,
                    online: false,
                })
            }
            Err(err) if !try_online => return Err(err),
            Err(_) => {}
        }
    }

    if !try_online {
        return Err("ollama non raggiungibile".to_string());
    }
    if cfg.api_key.trim().is_empty() {
        return Err(tr(Lang::It, "ai.no-key").to_string());
    }
    let model = ModelRouter::model(tier, cfg, false);
    let text = ask_openrouter(cfg, &model, question, max_lines)?;
    Ok(Reply {
        text,
        model,
        tier,
        online: true,
    })
}

fn messages(question: &str, max_lines: u32) -> Value {
    serde_json::json!([
        { "role": "system", "content": system_prompt(max_lines) },
        { "role": "user", "content": question }
    ])
}

fn ollama_ready(url: &str) -> bool {
    let probe = format!("{}/api/tags", url.trim_end_matches('/'));
    match ureq::get(&probe)
        .timeout(std::time::Duration::from_millis(350))
        .call()
    {
        // A 404 from some unrelated local service is not Ollama.
        Ok(reply) => (200..300).contains(&reply.status()),
        Err(_) => false,
    }
}

/// Read a JSON reply with a hard size cap: a misbehaving endpoint must not
/// be able to exhaust memory with an unbounded body.
fn read_json_capped(reply: ureq::Response) -> Result<Value, String> {
    use std::io::Read;
    let mut body = Vec::new();
    reply
        .into_reader()
        .take(256 * 1024)
        .read_to_end(&mut body)
        .map_err(|err| err.to_string())?;
    serde_json::from_slice(&body).map_err(|err| err.to_string())
}

fn ask_ollama(
    cfg: &AssistantConfig,
    model: &str,
    question: &str,
    max_lines: u32,
) -> Result<String, String> {
    let url = format!("{}/api/chat", cfg.ollama_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": model,
        "stream": false,
        "messages": messages(question, max_lines),
    });
    let reply = ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(60))
        .send_json(body)
        .map_err(|err| format!("ollama: {err}"))?;
    let value = read_json_capped(reply)?;
    let text = value["message"]["content"].as_str().unwrap_or_default();
    if text.is_empty() {
        return Err("ollama: empty answer".into());
    }
    Ok(clamp_lines(text, max_lines))
}

fn ask_openrouter(
    cfg: &AssistantConfig,
    model: &str,
    question: &str,
    max_lines: u32,
) -> Result<String, String> {
    let body = serde_json::json!({
        "model": model,
        "max_tokens": if max_lines <= 3 { 220 } else { 900 },
        "messages": messages(question, max_lines),
        // OpenRouter asks for these to attribute free usage.
        "app": "cp-desktop",
    });
    let reply = ureq::post("https://openrouter.ai/api/v1/chat/completions")
        .set("Authorization", &format!("Bearer {}", cfg.api_key.trim()))
        .set("Content-Type", "application/json")
        .set("HTTP-Referer", "https://github.com/gsepp86/cp-desktop")
        .set("X-Title", "CP-Desktop")
        .timeout(std::time::Duration::from_secs(60))
        .send_json(body)
        .map_err(|err| format!("openrouter: {err}"))?;
    let value = read_json_capped(reply)?;
    if let Some(error) = value["error"]["message"].as_str() {
        return Err(format!("openrouter: {error}"));
    }
    let text = value["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default();
    if text.is_empty() {
        return Err("openrouter: empty answer".into());
    }
    Ok(clamp_lines(text, max_lines))
}

/// Read an answer aloud, Siri style, when the settings ask for it.
pub fn speak(text: &str) {
    let one_line = clamp_lines(text, 2);
    // A model answer starting with '-' must not become a flag (espeak-ng
    // would happily read a file with -f). `--` ends option parsing where
    // supported; spd-say gets a leading space instead.
    let spawned = std::process::Command::new("spd-say")
        .args(["-w", &format!(" {one_line}")])
        .spawn();
    let child = match spawned {
        Ok(child) => Some(child),
        Err(_) => std::process::Command::new("espeak-ng")
            .args(["--", &one_line])
            .spawn()
            .ok(),
    };
    if let Some(mut child) = child {
        // Reap in a thread so the long-lived shell collects no zombies.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intents_run_offline() {
        assert_eq!(parse_intent("che ore sono?", Lang::It), Intent::Time);
        assert_eq!(
            parse_intent("apri firefox", Lang::It),
            Intent::OpenApp("firefox".into())
        );
        assert_eq!(parse_intent("volume 35", Lang::It), Intent::Volume(35));
        assert_eq!(parse_intent("mute", Lang::En), Intent::Mute(true));
        assert!(matches!(
            parse_intent("aggiungi domani 15:00 dentista", Lang::It),
            Intent::AddEvent(_)
        ));
        assert_eq!(
            parse_intent("qual è la capitale del Giappone?", Lang::It),
            Intent::Question("qual è la capitale del Giappone?".into())
        );
    }

    #[test]
    fn router_picks_from_the_question() {
        assert_eq!(
            ModelRouter::tier("perché il cielo è blu?"),
            ModelTier::Reasoning
        );
        assert_eq!(
            ModelRouter::tier("questo codice rust non compila"),
            ModelTier::Code
        );
        assert_eq!(ModelRouter::tier("che ore sono a Tokyo?"), ModelTier::Fast);
        assert_eq!(
            ModelRouter::model(ModelTier::Code, &AssistantConfig::default(), false),
            "qwen/qwen-2.5-coder-32b-instruct:free"
        );
    }

    #[test]
    fn answers_are_three_lines_by_default() {
        let long = "uno\ndue\ntre\nquattro\ncinque";
        assert_eq!(clamp_lines(long, 3), "uno\ndue\ntre…");
        assert!(wants_detail("approfondisci per favore"));
        assert!(!wants_detail("che ore sono?"));
    }

    #[test]
    fn intents_do_not_fire_on_substrings() {
        // Negations / opposite words must never lock or mute.
        assert!(matches!(
            parse_intent("sblocca lo schermo", Lang::It),
            Intent::Question(_)
        ));
        assert!(matches!(
            parse_intent("unlock screen", Lang::En),
            Intent::Question(_)
        ));
        assert_eq!(parse_intent("blocca lo schermo", Lang::It), Intent::Lock);
        assert!(matches!(
            parse_intent("how long is the commute", Lang::En),
            Intent::Question(_)
        ));
        assert!(matches!(
            parse_intent("qual è il volume di un cubo di 3 cm", Lang::It),
            Intent::Question(_)
        ));
        assert!(matches!(
            parse_intent("add 2 and 2", Lang::En),
            Intent::Question(_)
        ));
        assert!(matches!(
            parse_intent("apri la finestra", Lang::It),
            Intent::Question(_)
        ));
        assert_eq!(parse_intent("volume 30", Lang::It), Intent::Volume(30));
        assert_eq!(
            parse_intent("imposta il volume a 40", Lang::It),
            Intent::Volume(40)
        );
    }

    #[test]
    fn unknown_provider_never_goes_online() {
        for provider in ["none", "off", "local-only", "openrouterr"] {
            let cfg = AssistantConfig {
                provider: provider.into(),
                api_key: "sk-test".into(),
                ..AssistantConfig::default()
            };
            let err = ask(&cfg, "ciao").err().expect("must error");
            assert!(err.contains("sconosciuto"), "{provider}: {err}");
        }
    }
}
