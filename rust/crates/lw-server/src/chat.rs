use serde::Deserialize;
use serde_json::Value;

/// OpenAI-shaped chat request, limited to what the process engines can do.
#[derive(Debug, Deserialize)]
pub struct ChatRequest {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub stream: bool,
    /// Slot bank for a MoE model (omit for dense).
    #[serde(default)]
    pub moe_slots: Option<u32>,
    #[serde(default)]
    pub context: Option<u32>,
    #[serde(default)]
    pub threads: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    #[serde(default)]
    pub content: Value,
}

/// Flatten OpenAI content (string or array of parts) to plain text.
pub fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| match part {
                Value::String(s) => Some(s.clone()),
                Value::Object(o) => o.get("text").and_then(|t| t.as_str()).map(str::to_string),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub fn system_prompt(messages: &[ChatMessage]) -> Option<String> {
    let joined = messages
        .iter()
        .filter(|m| m.role == "system" || m.role == "developer")
        .map(|m| text_of(&m.content))
        .filter(|t| !t.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if joined.is_empty() {
        None
    } else {
        Some(joined)
    }
}

/// The last user turn is the prompt; the CLI applies the model's template.
/// Without a user turn, all non-system text is joined.
pub fn last_user_prompt(messages: &[ChatMessage]) -> String {
    if let Some(last) = messages.iter().rev().find(|m| m.role == "user") {
        return text_of(&last.content);
    }
    messages
        .iter()
        .filter(|m| m.role != "system" && m.role != "developer")
        .map(|m| text_of(&m.content))
        .filter(|t| !t.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The whole conversation as one prompt. The engine starts fresh for every
/// answer, so earlier turns have to travel with the question. The oldest
/// turns are dropped when it gets too long.
pub fn conversation_prompt(messages: &[ChatMessage]) -> String {
    const MAX_CHARS: usize = 12_000;
    let last = last_user_prompt(messages);
    let Some(end) = messages.iter().rposition(|m| m.role == "user") else {
        return last;
    };
    let mut turns = Vec::new();
    let mut length = last.chars().count();
    for message in messages[..end].iter().rev() {
        let name = match message.role.as_str() {
            "user" => "User",
            "assistant" => "Assistant",
            _ => continue,
        };
        let turn = format!("{name}: {}", text_of(&message.content).trim());
        length += turn.chars().count();
        if length > MAX_CHARS {
            break;
        }
        turns.push(turn);
    }
    if turns.is_empty() {
        return last;
    }
    turns.reverse();
    format!(
        "Conversation so far:\n{}\n\nAnswer the last message.\nUser: {last}",
        turns.join("\n")
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn earlier_turns_travel_with_the_question() {
        let one = [msg("user", json!("Hi"))];
        assert_eq!(conversation_prompt(&one), "Hi");
        let talk = [
            msg("system", json!("Be brief")),
            msg("user", json!("My cat is Mia")),
            msg("assistant", json!("Nice")),
            msg("user", json!("What is her name?")),
        ];
        let prompt = conversation_prompt(&talk);
        assert!(prompt.contains("User: My cat is Mia\nAssistant: Nice"));
        assert!(prompt.ends_with("User: What is her name?"));
        assert!(!prompt.contains("Be brief"));
        let long = [
            msg("user", json!("x".repeat(20_000))),
            msg("user", json!("short")),
        ];
        assert_eq!(conversation_prompt(&long), "short");
    }

    use super::*;
    use serde_json::json;

    fn msg(role: &str, content: Value) -> ChatMessage {
        ChatMessage {
            role: role.into(),
            content,
        }
    }

    #[test]
    fn flattens_string_and_parts() {
        assert_eq!(text_of(&json!("hello")), "hello");
        assert_eq!(
            text_of(&json!([{"type": "text", "text": "a"}, {"type": "image_url"}]))
                .lines()
                .count(),
            1
        );
    }

    #[test]
    fn system_messages_are_joined() {
        let messages = vec![
            msg("system", json!("Be brief.")),
            msg("user", json!("Hi")),
            msg("developer", json!("No emojis.")),
        ];
        assert_eq!(system_prompt(&messages).unwrap(), "Be brief.\nNo emojis.");
        assert!(system_prompt(&[msg("user", json!("Hi"))]).is_none());
    }

    #[test]
    fn last_user_turn_is_the_prompt() {
        let messages = vec![
            msg("user", json!("first")),
            msg("assistant", json!("answer")),
            msg("user", json!("second")),
        ];
        assert_eq!(last_user_prompt(&messages), "second");
        assert_eq!(last_user_prompt(&[msg("assistant", json!("only"))]), "only");
    }
}
