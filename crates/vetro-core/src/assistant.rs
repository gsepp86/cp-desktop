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
    "firefox", "terminale", "terminal", "calendario", "calendar", "impostazioni", "settings",
    "file", "files", "editor", "code", "vetro",
];

fn contains_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

/// Parse a request in Italian or English. Anything that is not an action is a
/// question for the model.
pub fn parse_intent(text: &str, lang: Lang) -> Intent {
    let lower = text.trim().to_lowercase();
    let _ = lang;
    if lower.is_empty() {
        return Intent::Question(String::new());
    }

    if contains_any(&lower, &["che ore", "che ora", "what time", "the time"]) {
        return Intent::Time;
    }
    if contains_any(&lower, &["che giorno", "che data", "what day", "what date"]) {
        return Intent::Date;
    }
    if contains_any(&lower, &["blocca", "lock"]) && lower.split_whitespace().count() <= 3 {
        return Intent::Lock;
    }
    if contains_any(&lower, &["salvaschermo", "screensaver"])
        && lower.split_whitespace().count() <= 3
    {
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
                return Intent::Search(rest.replace("cerca", "").replace("search", "").trim().to_string());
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
            if adder.starts_with("ricordami") || adder.starts_with("remind") {
                return Intent::AddReminder(rest.to_string());
            }
            if looks_like_time(rest) || looks_like_date(rest) {
                return Intent::AddEvent(rest.to_string());
            }
            return Intent::AddReminder(rest.to_string());
        }
    }

    // Volume: "volume 30", "alza il volume", "mute", "zitto".
    if contains_any(&lower, &["volume", "volume"]) {
        if let Some(number) = first_number(&lower) {
            return Intent::Volume(number.min(100) as u8);
        }
        if contains_any(&lower, &["alza", "su", "up", "più"]) {
            return Intent::Volume(75);
        }
        if contains_any(&lower, &["abbassa", "giù", "down", "meno"]) {
            return Intent::Volume(25);
        }
    }
    if contains_any(&lower, &["muto", "mute", "silenzia", "silenzioso"]) {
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
        && (text.contains(':') || contains_any(text, &["domani", "tomorrow", "oggi", "today", "lunedì", "monday"]))
}

fn looks_like_date(text: &str) -> bool {
    contains_any(
        text,
        &[
            "domani", "tomorrow", "oggi", "today", "lunedì", "monday", "martedì", "tuesday",
            "mercoledì", "wednesday", "giovedì", "thursday", "venerdì", "friday", "sabato",
            "saturday", "domenica", "sunday", "gennaio", "january", "prossim",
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
            "codice", "code", "rust", "python", "javascript", "bash", "shell", "errore",
            "error", "compila", "compiler", "funzione", "function", "regex", "git", "panic",
            "stack trace", "typescript", "sql",
        ];
        if code_words.iter().any(|word| lower.contains(word)) {
            return ModelTier::Code;
        }
        let reasoning_words = [
            "perché", "perche", "why", "dimostra", "prove", "calcola", "calculate", "confronta",
            "compare", "pianifica", "plan", "spiega", "explain", "differenza", "difference",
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

/// Ask the model. Local Ollama first (free and private), then OpenRouter.
pub fn ask(cfg: &AssistantConfig, question: &str) -> Result<Reply, String> {
    if !cfg.enabled {
        return Err(tr(Lang::It, "ai.disabled").to_string());
    }
    let tier = ModelRouter::tier(question);
    let detail = wants_detail(question);
    let max_lines = if detail { 12 } else { cfg.max_lines.max(1) };
    let provider = cfg.provider.trim().to_lowercase();
    let use_local = provider == "ollama"
        || (provider.is_empty() || provider == "auto") && ollama_ready(&cfg.ollama_url);

    if use_local || provider == "ollama" {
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
            Err(err) if provider == "ollama" => return Err(err),
            Err(_) => {}
        }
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
    match ureq::get(&probe).timeout(std::time::Duration::from_millis(350)).call() {
        Ok(_) => true,
        Err(_) => false,
    }
}

fn ask_ollama(
    cfg: &AssistantConfig,
    model: &str,
    question: &str,
    max_lines: u32,
) -> Result<String, String> {
    let url = format!(
        "{}/api/chat",
        cfg.ollama_url.trim_end_matches('/').to_string()
    );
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
    let value: Value = reply.into_json().map_err(|err| err.to_string())?;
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
    let value: Value = reply.into_json().map_err(|err| err.to_string())?;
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
    if std::process::Command::new("spd-say")
        .args(["-w", &one_line])
        .spawn()
        .is_err()
    {
        let _ = std::process::Command::new("espeak-ng").arg(&one_line).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intents_run_offline() {
        assert_eq!(parse_intent("che ore sono?", Lang::It), Intent::Time);
        assert_eq!(parse_intent("apri firefox", Lang::It), Intent::OpenApp("firefox".into()));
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
}
