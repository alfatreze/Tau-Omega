//! Multi-provider LLM HTTP client for **Bit** (`OpenAI`, `Claude / Anthropic`, `Gemini`,
//! `Ollama`, and local OpenAI-compatible servers such as LM Studio / llama.cpp).
//!
//! Uses synchronous `ureq = "3"` with explicit timeouts and `http_status_as_error(false)`
//! so API error messages are surfaced cleanly without panics or leaked secrets.

use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tau_engine::bit_ai::{
    BitConnectionTestResult, BitMessage, BitProviderKind, BitProviderProfile, BitRole,
};

const MAX_AI_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
const DEFAULT_BASE_URLS: &[(&str, &str)] = &[
    ("openai", "https://api.openai.com/v1"),
    ("anthropic", "https://api.anthropic.com/v1"),
    ("gemini", "https://generativelanguage.googleapis.com/v1beta"),
    ("ollama", "http://localhost:11434"),
    ("openai_compatible", "http://localhost:1234/v1"),
];

fn build_agent(timeout_secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(6)))
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .user_agent(concat!("Tau-Omega/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn resolved_base_url(profile: &BitProviderProfile) -> String {
    let trimmed = profile.base_url.trim().trim_end_matches('/');
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let key = match profile.provider {
        BitProviderKind::Openai => "openai",
        BitProviderKind::Anthropic => "anthropic",
        BitProviderKind::Gemini => "gemini",
        BitProviderKind::Ollama => "ollama",
        BitProviderKind::OpenaiCompatible => "openai_compatible",
        BitProviderKind::Offline => return String::new(),
    };
    DEFAULT_BASE_URLS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| (*v).to_string())
        .unwrap_or_default()
}

fn ollama_root_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if let Some(prefix) = trimmed.strip_suffix("/v1") {
        prefix.trim_end_matches('/').to_string()
    } else {
        trimmed.to_string()
    }
}

/// Calls the configured LLM provider and returns its raw assistant text reply.
pub fn chat_completion(
    profile: &BitProviderProfile,
    api_key: Option<&str>,
    system_prompt: &str,
    history: &[BitMessage],
) -> Result<String, String> {
    if profile.provider == BitProviderKind::Offline {
        return Err("Offline mode uses local deterministic parsing.".to_string());
    }

    if profile.provider.requires_api_key() && api_key.map(str::trim).unwrap_or("").is_empty() {
        return Err(format!(
            "No API key saved for {}. Add one in Settings → Bit AI.",
            profile.provider.display_name()
        ));
    }

    let agent = build_agent(45);
    let base = resolved_base_url(profile);

    match profile.provider {
        BitProviderKind::Openai | BitProviderKind::OpenaiCompatible => {
            let url = format!("{base}/chat/completions");
            let use_json_mode = profile.provider == BitProviderKind::Openai;
            let payload =
                build_openai_chat_payload(&profile.model, system_prompt, history, use_json_mode);
            let mut req = agent
                .post(&url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json");
            if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
                req = req.header("Authorization", &format!("Bearer {key}"));
            }
            let (status, val) = send_json_post(req, &payload, profile.provider.display_name())?;
            if status >= 400 {
                return Err(format_provider_error(profile.provider, status, &val));
            }
            extract_openai_reply(&val)
        }
        BitProviderKind::Anthropic => {
            let url = format!("{base}/messages");
            let payload = build_anthropic_chat_payload(&profile.model, system_prompt, history);
            let key = api_key.map(str::trim).unwrap_or("");
            let req = agent
                .post(&url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01");
            let (status, val) = send_json_post(req, &payload, profile.provider.display_name())?;
            if status >= 400 {
                return Err(format_provider_error(profile.provider, status, &val));
            }
            extract_anthropic_reply(&val)
        }
        BitProviderKind::Gemini => {
            let model = profile.model.trim().trim_start_matches("models/");
            let url = format!("{base}/models/{model}:generateContent");
            let payload = build_gemini_chat_payload(system_prompt, history);
            let key = api_key.map(str::trim).unwrap_or("");
            let req = agent
                .post(&url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .header("x-goog-api-key", key);
            let (status, val) = send_json_post(req, &payload, profile.provider.display_name())?;
            if status >= 400 {
                return Err(format_provider_error(profile.provider, status, &val));
            }
            extract_gemini_reply(&val)
        }
        BitProviderKind::Ollama => {
            let root = ollama_root_url(&base);
            let url = format!("{root}/api/chat");
            let payload = build_ollama_chat_payload(&profile.model, system_prompt, history);
            let req = agent
                .post(&url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json");
            let (status, val) = send_json_post(req, &payload, profile.provider.display_name())?;
            if status >= 400 {
                return Err(format_provider_error(profile.provider, status, &val));
            }
            extract_ollama_reply(&val)
        }
        BitProviderKind::Offline => unreachable!(),
    }
}

/// Fetches available model names from the provider (useful for Ollama local discovery,
/// OpenAI, Claude, Gemini, or LM Studio / llama.cpp servers).
pub fn list_provider_models(
    profile: &BitProviderProfile,
    api_key: Option<&str>,
) -> Result<Vec<String>, String> {
    if profile.provider == BitProviderKind::Offline {
        return Ok(vec!["built-in".to_string()]);
    }

    if profile.provider.requires_api_key() && api_key.map(str::trim).unwrap_or("").is_empty() {
        return Err(format!(
            "Add an API key for {} first to fetch its live model list.",
            profile.provider.display_name()
        ));
    }

    let agent = build_agent(12);
    let base = resolved_base_url(profile);

    match profile.provider {
        BitProviderKind::Openai | BitProviderKind::OpenaiCompatible => {
            let url = format!("{base}/models");
            let mut req = agent.get(&url).header("Accept", "application/json");
            if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
                req = req.header("Authorization", &format!("Bearer {key}"));
            }
            let (status, val) = send_json_get(req, profile.provider.display_name())?;
            if status >= 400 {
                return Err(format_provider_error(profile.provider, status, &val));
            }
            Ok(extract_openai_models(&val))
        }
        BitProviderKind::Anthropic => {
            let url = format!("{base}/models");
            let key = api_key.map(str::trim).unwrap_or("");
            let req = agent
                .get(&url)
                .header("Accept", "application/json")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01");
            let (status, val) = send_json_get(req, profile.provider.display_name())?;
            if status >= 400 {
                return Err(format_provider_error(profile.provider, status, &val));
            }
            Ok(extract_openai_models(&val))
        }
        BitProviderKind::Gemini => {
            let url = format!("{base}/models");
            let key = api_key.map(str::trim).unwrap_or("");
            let req = agent
                .get(&url)
                .header("Accept", "application/json")
                .header("x-goog-api-key", key);
            let (status, val) = send_json_get(req, profile.provider.display_name())?;
            if status >= 400 {
                return Err(format_provider_error(profile.provider, status, &val));
            }
            Ok(extract_gemini_models(&val))
        }
        BitProviderKind::Ollama => {
            let root = ollama_root_url(&base);
            let url = format!("{root}/api/tags");
            let req = agent.get(&url).header("Accept", "application/json");
            let (status, val) = send_json_get(req, profile.provider.display_name())?;
            if status >= 400 {
                return Err(format_provider_error(profile.provider, status, &val));
            }
            Ok(extract_ollama_models(&val))
        }
        BitProviderKind::Offline => unreachable!(),
    }
}

/// Runs a fast health/authentication check against the selected provider profile.
pub fn test_provider_connection(
    profile: &BitProviderProfile,
    api_key: Option<&str>,
) -> BitConnectionTestResult {
    let started = Instant::now();
    if profile.provider == BitProviderKind::Offline {
        return BitConnectionTestResult {
            ok: true,
            provider: profile.provider,
            model: "built-in".to_string(),
            latency_ms: 0,
            detail: "Built-in offline assistant is always ready with zero external calls."
                .to_string(),
        };
    }

    if profile.provider.requires_api_key() && api_key.map(str::trim).unwrap_or("").is_empty() {
        return BitConnectionTestResult {
            ok: false,
            provider: profile.provider,
            model: profile.model.clone(),
            latency_ms: started.elapsed().as_millis() as u32,
            detail: "Missing API key in OS Keychain.".to_string(),
        };
    }

    match list_provider_models(profile, api_key) {
        Ok(models) => {
            let latency_ms = started.elapsed().as_millis() as u32;
            let detail = if models.is_empty() {
                format!(
                    "Connected to {} (no models reported at endpoint).",
                    profile.provider.display_name()
                )
            } else if models.iter().any(|m| m == &profile.model) {
                format!(
                    "Connected to {} — model \"{}\" verified ({} models available).",
                    profile.provider.display_name(),
                    profile.model,
                    models.len()
                )
            } else {
                format!(
                    "Connected to {} ({} models available; configured model \"{}\" can still be tested or swapped).",
                    profile.provider.display_name(),
                    models.len(),
                    profile.model
                )
            };
            BitConnectionTestResult {
                ok: true,
                provider: profile.provider,
                model: profile.model.clone(),
                latency_ms,
                detail,
            }
        }
        Err(err) => BitConnectionTestResult {
            ok: false,
            provider: profile.provider,
            model: profile.model.clone(),
            latency_ms: started.elapsed().as_millis() as u32,
            detail: err,
        },
    }
}

fn send_json_post(
    req: ureq::RequestBuilder<ureq::typestate::WithBody>,
    payload: &Value,
    provider_label: &str,
) -> Result<(u16, Value), String> {
    let body = serde_json::to_string(payload)
        .map_err(|e| format!("Failed to serialize {provider_label} request: {e}"))?;
    let mut resp = req
        .send(body.as_bytes())
        .map_err(|e| format!("{provider_label} request failed: {e}"))?;
    let status = resp.status().as_u16();
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_AI_RESPONSE_BYTES)
        .read_to_vec()
        .map_err(|e| format!("Failed reading {provider_label} response: {e}"))?;
    let val = serde_json::from_slice::<Value>(&bytes)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes).to_string() }));
    Ok((status, val))
}

fn send_json_get(
    req: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    provider_label: &str,
) -> Result<(u16, Value), String> {
    let mut resp = req
        .call()
        .map_err(|e| format!("{provider_label} request failed: {e}"))?;
    let status = resp.status().as_u16();
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_AI_RESPONSE_BYTES)
        .read_to_vec()
        .map_err(|e| format!("Failed reading {provider_label} response: {e}"))?;
    let val = serde_json::from_slice::<Value>(&bytes)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes).to_string() }));
    Ok((status, val))
}

// ---------------------------------------------------------------------------
// Pure payload builders & extractors (unit-tested cleanly without network)
// ---------------------------------------------------------------------------

pub(crate) fn build_openai_chat_payload(
    model: &str,
    system_prompt: &str,
    history: &[BitMessage],
    json_mode: bool,
) -> Value {
    let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
    for msg in history {
        messages.push(json!({
            "role": match msg.role {
                BitRole::User => "user",
                BitRole::Assistant => "assistant",
            },
            "content": msg.content,
        }));
    }
    let mut root = json!({
        "model": model,
        "temperature": 0.2,
        "messages": messages,
    });
    if json_mode {
        root["response_format"] = json!({ "type": "json_object" });
    }
    root
}

pub(crate) fn build_anthropic_chat_payload(
    model: &str,
    system_prompt: &str,
    history: &[BitMessage],
) -> Value {
    let messages: Vec<Value> = history
        .iter()
        .map(|msg| {
            json!({
                "role": match msg.role {
                    BitRole::User => "user",
                    BitRole::Assistant => "assistant",
                },
                "content": msg.content,
            })
        })
        .collect();
    json!({
        "model": model,
        "max_tokens": 1024,
        "temperature": 0.2,
        "system": system_prompt,
        "messages": messages,
    })
}

pub(crate) fn build_gemini_chat_payload(system_prompt: &str, history: &[BitMessage]) -> Value {
    let contents: Vec<Value> = history
        .iter()
        .map(|msg| {
            json!({
                "role": match msg.role {
                    BitRole::User => "user",
                    BitRole::Assistant => "model",
                },
                "parts": [{ "text": msg.content }],
            })
        })
        .collect();
    json!({
        "system_instruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": contents,
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json",
        }
    })
}

pub(crate) fn build_ollama_chat_payload(
    model: &str,
    system_prompt: &str,
    history: &[BitMessage],
) -> Value {
    let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
    for msg in history {
        messages.push(json!({
            "role": match msg.role {
                BitRole::User => "user",
                BitRole::Assistant => "assistant",
            },
            "content": msg.content,
        }));
    }
    json!({
        "model": model,
        "stream": false,
        "format": "json",
        "messages": messages,
    })
}

pub(crate) fn extract_openai_reply(val: &Value) -> Result<String, String> {
    val.pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "OpenAI response did not contain message content.".to_string())
}

pub(crate) fn extract_anthropic_reply(val: &Value) -> Result<String, String> {
    let Some(items) = val.get("content").and_then(|v| v.as_array()) else {
        return Err("Anthropic response did not contain content blocks.".to_string());
    };
    let joined: String = items
        .iter()
        .filter_map(|item| item.get("text").and_then(|t| t.as_str()))
        .collect::<Vec<_>>()
        .join("\n");
    if joined.trim().is_empty() {
        Err("Anthropic response contained no text output.".to_string())
    } else {
        Ok(joined)
    }
}

pub(crate) fn extract_gemini_reply(val: &Value) -> Result<String, String> {
    let Some(parts) = val
        .pointer("/candidates/0/content/parts")
        .and_then(|v| v.as_array())
    else {
        return Err("Gemini response did not contain candidate content.".to_string());
    };
    let joined: String = parts
        .iter()
        .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
        .collect::<Vec<_>>()
        .join("\n");
    if joined.trim().is_empty() {
        Err("Gemini response contained empty text output.".to_string())
    } else {
        Ok(joined)
    }
}

pub(crate) fn extract_ollama_reply(val: &Value) -> Result<String, String> {
    val.pointer("/message/content")
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Ollama response did not contain message content.".to_string())
}

pub(crate) fn extract_openai_models(val: &Value) -> Vec<String> {
    let mut ids: Vec<String> = val
        .get("data")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("id").and_then(|id| id.as_str()))
        .map(ToString::to_string)
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

pub(crate) fn extract_gemini_models(val: &Value) -> Vec<String> {
    let mut ids: Vec<String> = val
        .get("models")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter(|item| {
            item.get("supportedGenerationMethods")
                .and_then(|m| m.as_array())
                .is_some_and(|methods| {
                    methods
                        .iter()
                        .any(|m| m.as_str() == Some("generateContent"))
                })
        })
        .filter_map(|item| item.get("name").and_then(|n| n.as_str()))
        .map(|name| name.trim_start_matches("models/").to_string())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

pub(crate) fn extract_ollama_models(val: &Value) -> Vec<String> {
    let mut names: Vec<String> = val
        .get("models")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("name").and_then(|n| n.as_str()))
        .map(ToString::to_string)
        .collect();
    names.sort();
    names.dedup();
    names
}

pub(crate) fn format_provider_error(provider: BitProviderKind, status: u16, val: &Value) -> String {
    let msg = val
        .pointer("/error/message")
        .and_then(|v| v.as_str())
        .or_else(|| val.get("error").and_then(|v| v.as_str()))
        .or_else(|| val.get("message").and_then(|v| v.as_str()))
        .or_else(|| val.get("raw").and_then(|v| v.as_str()))
        .unwrap_or("Unexpected HTTP error");
    format!(
        "{} returned HTTP {}: {}",
        provider.display_name(),
        status,
        msg.trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_history() -> Vec<BitMessage> {
        vec![BitMessage {
            role: BitRole::User,
            content: "search all Zelda games and add to my Analogue Pocket".into(),
        }]
    }

    #[test]
    fn openai_payload_and_reply_roundtrip() {
        let payload = build_openai_chat_payload("gpt-4o-mini", "SYS", &sample_history(), true);
        assert_eq!(payload["model"], "gpt-4o-mini");
        assert_eq!(payload["response_format"]["type"], "json_object");
        assert_eq!(payload["messages"][0]["role"], "system");
        assert_eq!(payload["messages"][1]["role"], "user");

        let resp = json!({
            "choices": [{ "message": { "content": "{\"kind\":\"add_to_card\",\"query\":\"Zelda\"}" } }]
        });
        assert!(extract_openai_reply(&resp).unwrap().contains("Zelda"));
    }

    #[test]
    fn anthropic_payload_and_reply_roundtrip() {
        let payload =
            build_anthropic_chat_payload("claude-sonnet-4-20250514", "SYS", &sample_history());
        assert_eq!(payload["system"], "SYS");
        assert_eq!(payload["messages"][0]["role"], "user");

        let resp = json!({
            "content": [{ "type": "text", "text": "{\"kind\":\"search_only\",\"query\":\"Metroid\"}" }]
        });
        assert!(extract_anthropic_reply(&resp).unwrap().contains("Metroid"));
    }

    #[test]
    fn gemini_payload_and_model_filter_roundtrip() {
        let payload = build_gemini_chat_payload("SYS", &sample_history());
        assert_eq!(payload["system_instruction"]["parts"][0]["text"], "SYS");
        assert_eq!(
            payload["generationConfig"]["responseMimeType"],
            "application/json"
        );

        let resp = json!({
            "candidates": [{ "content": { "parts": [{ "text": "{\"kind\":\"help\"}" }] } }]
        });
        assert_eq!(extract_gemini_reply(&resp).unwrap(), "{\"kind\":\"help\"}");

        let models_json = json!({
            "models": [
                { "name": "models/gemini-2.5-flash", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/embedding-001", "supportedGenerationMethods": ["embedContent"] }
            ]
        });
        assert_eq!(
            extract_gemini_models(&models_json),
            vec!["gemini-2.5-flash"]
        );
    }

    #[test]
    fn ollama_url_and_models_roundtrip() {
        assert_eq!(
            ollama_root_url("http://localhost:11434/v1/"),
            "http://localhost:11434"
        );
        let payload = build_ollama_chat_payload("llama3.2", "SYS", &sample_history());
        assert_eq!(payload["stream"], false);
        assert_eq!(payload["format"], "json");

        let tags = json!({
            "models": [
                { "name": "qwen2.5:7b" },
                { "name": "llama3.2" }
            ]
        });
        assert_eq!(extract_ollama_models(&tags), vec!["llama3.2", "qwen2.5:7b"]);
    }

    #[test]
    fn provider_error_formatter_reads_nested_messages() {
        let err = format_provider_error(
            BitProviderKind::Openai,
            401,
            &json!({ "error": { "message": "Incorrect API key provided." } }),
        );
        assert!(err.contains("401"));
        assert!(err.contains("Incorrect API key"));
    }
}
