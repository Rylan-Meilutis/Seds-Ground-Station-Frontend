// The WebKit reply is sent only after UIKit or AppKit reports the outcome.
use dioxus::prelude::document;
use serde::Deserialize;

#[derive(Deserialize)]
struct IconReply {
    id: Option<String>,
    error: Option<String>,
}

async fn request(action: &str, id: Option<&str>) -> Result<String, String> {
    let mut bridge = document::eval(
        r#"
        const request = await dioxus.recv();
        try {
            const handler = window.webkit?.messageHandlers?.gs26AppIcon;
            if (!handler) throw new Error("The app icon control is unavailable.");
            const id = await handler.postMessage(request);
            dioxus.send({id});
        } catch (error) {
            dioxus.send({error: String(error?.message || error)});
        }
        "#,
    );
    let unavailable = || "The app icon control is unavailable.".to_owned();
    bridge
        .send(serde_json::json!({ "action": action, "id": id }))
        .map_err(|_| unavailable())?;
    let reply = bridge
        .recv::<IconReply>()
        .await
        .map_err(|_| unavailable())?;
    reply
        .id
        .ok_or_else(|| reply.error.unwrap_or_else(unavailable))
}

pub(super) async fn current() -> Result<String, String> {
    request("current", None).await
}

pub(super) async fn apply(id: &str) -> Result<(), String> {
    let applied = request("apply", Some(id)).await?;
    if applied == id {
        Ok(())
    } else {
        Err("The app icon could not be changed.".into())
    }
}
