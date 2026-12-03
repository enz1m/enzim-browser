//! Text and caller-owned function calls over the system AI broker.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, BufReader};
use tokio::net::unix::pipe::Receiver;
use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue};
use zbus::{Connection, Proxy};

const NAME: &str = "org.enzimos.AI1";
const PATH: &str = "/org/enzimos/AI1";
const MAX_REQUEST: usize = 96 * 1024;
const MAX_STREAM: usize = 1024 * 1024;
type Options = HashMap<String, OwnedValue>;

fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}

pub(super) fn available() -> Result<bool, String> {
    let unavailable = || "Could not check the system AI service.".to_owned();
    runtime().map_err(|_| unavailable())?.block_on(async {
        let discovery = async {
            let Ok(bus) = Connection::session().await else {
                return Ok(false);
            };
            let opts = HashMap::from([("capabilities", zbus::zvariant::Value::from(vec!["chat"]))]);
            let reply = bus
                .call_method(
                    Some(NAME),
                    PATH,
                    Some("org.enzimos.AI1.Capabilities"),
                    "GetCapabilities",
                    &(opts,),
                )
                .await;
            let caps: HashMap<String, Options> = match reply {
                Ok(reply) => reply.body().deserialize().map_err(|_| unavailable())?,
                Err(zbus::Error::MethodError(name, _, _))
                    if matches!(
                        name.as_str(),
                        "org.freedesktop.DBus.Error.ServiceUnknown"
                            | "org.freedesktop.DBus.Error.NameHasNoOwner"
                            | "org.freedesktop.DBus.Error.UnknownMethod"
                            | "org.freedesktop.DBus.Error.UnknownInterface"
                    ) =>
                {
                    return Ok(false);
                }
                Err(_) => return Err(unavailable()),
            };
            let state = caps
                .get("chat")
                .and_then(|c| c.get("state"))
                .and_then(|state| <&str>::try_from(state).ok());
            match state {
                Some("ready") => Ok(true),
                Some("denied") => Err("Browser cannot access the system AI service.".into()),
                None | Some("disabled" | "unavailable" | "installable") => Ok(false),
                Some(_) => Err(unavailable()),
            }
        };
        tokio::time::timeout(Duration::from_secs(3), discovery)
            .await
            .unwrap_or_else(|_| Err(unavailable()))
    })
}

pub(super) fn body(messages: &[Value], tools: &[Value]) -> Value {
    // Drop old exchanges as units so a tool result never loses its call.
    let mut messages: Vec<_> = messages
        .iter()
        .cloned()
        .map(|mut message| {
            if let Some(parts) = message["content"].as_array() {
                let mut text = parts
                    .iter()
                    .filter_map(|p| p["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                if parts.iter().any(|p| p["type"] == "image_url") {
                    text.push_str("\n(An image is unavailable to the system text model.)");
                }
                message["content"] = json!(text);
            }
            message
        })
        .collect();
    loop {
        let request = json!({"messages": messages, "tools": tools});
        if messages.len() <= 64 && request.to_string().len() <= MAX_REQUEST {
            return request;
        }
        // Keep the system prompt and the current exchange, even when it exceeds
        // the budget. The caller reports that limit without sending anything.
        let Some(next) = messages.iter().enumerate().skip(2).find_map(|(i, m)| {
            (m["role"] == "user"
                && m["content"].as_str().is_some_and(|text| {
                    !text.starts_with("(From the browser:")
                        && !text.starts_with("(The screenshot you took.)")
                }))
            .then_some(i)
        }) else {
            return request;
        };
        messages.drain(1..next);
    }
}

pub(super) fn stream(
    body: &Value,
    cancel: &AtomicBool,
    mut event: impl FnMut(&str) -> Result<bool, String>,
) -> Result<(), String> {
    let raw = body.to_string();
    if raw.len() > MAX_REQUEST || body["messages"].as_array().is_some_and(|m| m.len() > 64) {
        return Err("The conversation exceeds the system AI request limit.".into());
    }
    let unreachable = || "System AI could not be reached.".to_owned();
    runtime().map_err(|_| unreachable())?.block_on(async {
        // The connection belongs to this request. Dropping it also cancels a
        // pending consent dialog, even before Complete has returned its path.
        let request = async {
            let bus = Connection::session().await.map_err(|_| unreachable())?;
            let chat = Proxy::new(&bus, NAME, PATH, "org.enzimos.AI1.Chat")
                .await
                .map_err(|_| unreachable())?;
            let (path, output): (OwnedObjectPath, OwnedFd) = chat
                .call("Complete", &(raw, Options::new()))
                .await
                .map_err(|error| error.to_string())?;
            let request = Proxy::new(&bus, NAME, path, "org.enzimos.AI1.Request")
                .await
                .map_err(|_| unreachable())?;
            let output = Receiver::from_owned_fd(output.into()).map_err(|_| unreachable())?;
            let mut reader = BufReader::new(output.take(MAX_STREAM as u64 + 1));
            let mut total = 0;
            let mut line = String::new();
            loop {
                line.clear();
                let bytes = reader
                    .read_line(&mut line)
                    .await
                    .map_err(|_| unreachable())?;
                if bytes == 0 {
                    break;
                }
                total += bytes;
                if total > MAX_STREAM {
                    return Err("System AI exceeded its response limit.".into());
                }
                if !event(line.trim_end())? {
                    return Ok(());
                }
            }
            loop {
                match request.call::<_, _, (u32, Options)>("GetResult", &()).await {
                    Ok((0, _)) => {
                        event("[DONE]")?;
                        return Ok(());
                    }
                    Ok((1, _)) => return Err("The system AI request was cancelled.".into()),
                    Ok((_, result)) => return Err(failure(&result)),
                    Err(zbus::Error::MethodError(name, _, _))
                        if name.as_str() == "org.enzimos.AI1.Error.Busy" =>
                    {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    Err(_) => return Err(unreachable()),
                }
            }
        };
        let cancelled = async {
            while !cancel.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::select! {
            biased;
            () = cancelled => Ok(()),
            // The broker's own limit starts after the person answers its consent
            // prompt, which may wait up to five minutes.
            result = tokio::time::timeout(Duration::from_secs(450), request) => {
                result.unwrap_or_else(|_| Err("System AI stopped answering.".into()))
            }
        }
    })
}

/// A sentence for a failed request, from the broker's error name and reason.
fn failure(result: &Options) -> String {
    let text = |key: &str| {
        result
            .get(key)
            .and_then(|value| <&str>::try_from(value).ok())
            .unwrap_or_default()
    };
    match (text("error"), text("reason"), text("message")) {
        ("Denied", _, _) => "Browser was not allowed to use the system AI.".into(),
        ("Disabled", _, _) => "System AI is turned off in Settings.".into(),
        ("NotInstalled", _, _) => "System AI has no text model installed.".into(),
        ("Busy", _, "local AI memory headroom") | ("Internal", "worker-out-of-memory", _) => {
            "Not enough memory for on-device AI right now. Close some apps or select a smaller model in Settings.".into()
        }
        ("Busy", _, _) => "System AI is busy. Try again in a moment.".into(),
        ("TooLarge", _, _) => "The conversation exceeds the system AI request limit.".into(),
        ("InvalidInput", _, "text does not fit the local model") => {
            "The conversation is too long for the on-device model. Start a new chat or increase the context length in Settings.".into()
        }
        ("Internal", "timeout", _) => "System AI took too long to answer.".into(),
        _ => "System AI could not complete the request.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_read_as_sentences() {
        let text = |value: &str| {
            OwnedValue::try_from(zbus::zvariant::Value::from(value)).expect("string value")
        };
        let result = |error: &str, reason: &str, message: &str| -> Options {
            HashMap::from([
                ("error".to_owned(), text(error)),
                ("reason".to_owned(), text(reason)),
                ("message".to_owned(), text(message)),
            ])
        };
        assert_eq!(
            failure(&result("Internal", "timeout", "timeout")),
            "System AI took too long to answer."
        );
        assert!(failure(&result("Denied", "", "")).starts_with("Browser was not allowed"));
        for details in [
            result("Busy", "", "local AI memory headroom"),
            result("Internal", "worker-out-of-memory", "worker-out-of-memory"),
        ] {
            let message = failure(&details);
            assert!(message.starts_with("Not enough memory for on-device AI right now."));
            assert!(!crate::assistant::provider::retryable(&message));
        }
        assert!(crate::assistant::provider::retryable(&failure(&result(
            "Busy",
            "",
            "local text engine busy",
        ))));
        assert!(
            failure(&result(
                "InvalidInput",
                "",
                "text does not fit the local model"
            ))
            .starts_with("The conversation is too long for the on-device model.")
        );
        assert_eq!(
            failure(&Options::new()),
            "System AI could not complete the request."
        );
    }

    #[test]
    fn keeps_function_exchanges_intact_when_trimming_context() {
        let messages = vec![
            json!({"role":"system","content":"Guide"}),
            json!({"role":"user","content":"x".repeat(MAX_REQUEST)}),
            json!({"role":"assistant","content":"Old reply"}),
            json!({"role":"user","content":"Read the tab."}),
            json!({"role":"assistant","tool_calls":[{"id":"call_1","type":"function","function":{"name":"read_tab","arguments":"{}"}}]}),
            json!({"role":"tool","tool_call_id":"call_1","content":"Tab contents"}),
        ];
        let result = body(&messages, &[]);
        assert_eq!(result["messages"].as_array().unwrap().len(), 4);
        assert_eq!(result["messages"][0], messages[0]);
        assert_eq!(result["messages"][2], messages[4]);
        assert_eq!(result["messages"][3], messages[5]);
    }

    #[test]
    fn the_system_text_model_gets_no_image_bytes() {
        let result = body(
            &[json!({"role":"user","content":[
                {"type":"text","text":"Read this"},
                {"type":"image_url","image_url":{"url":"data:image/jpeg;base64,private-image"}},
            ]})],
            &[],
        );
        assert_eq!(
            result["messages"][0]["content"],
            "Read this\n(An image is unavailable to the system text model.)",
        );
        assert!(!result.to_string().contains("private-image"));
    }
}
