//! Local server that receives the agents' hooks and commands.

use std::io::Read;
use std::sync::{Arc, Weak};

use anyhow::{Result, anyhow};
use serde_json::{Value, json};
use tiny_http::{Method, Request, Response, Server};

use crate::hub::Hub;

const MAX_BODY: u64 = 1024 * 1024;

/// Listens on 127.0.0.1 only; each agent has its own token, which also identifies it.
pub(crate) fn serve(hub: &Arc<Hub>) -> Result<String> {
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow!("hooks server: {e}"))?;
    let addr = server
        .server_addr()
        .to_ip()
        .ok_or_else(|| anyhow!("hooks server has no IP address"))?;
    let weak: Weak<Hub> = Arc::downgrade(hub);
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let Some(hub) = weak.upgrade() else { break };
            // A permission request may wait for minutes without blocking the other hooks.
            std::thread::spawn(move || handle(&hub, request));
        }
    });
    Ok(format!("http://{addr}"))
}

fn handle(hub: &Arc<Hub>, mut request: Request) {
    let agent = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Bearer "))
        .and_then(|token| hub.agent_for_token(token));
    let (code, body) = match agent {
        None => (401, json!({ "error": "invalid token" })),
        Some(id) => match route(hub, &id, &mut request) {
            Ok(value) => (200, value),
            Err(e) => (400, json!({ "error": format!("{e:#}") })),
        },
    };
    let _ = request.respond(Response::from_string(body.to_string()).with_status_code(code));
}

fn route(hub: &Arc<Hub>, id: &str, request: &mut Request) -> Result<Value> {
    let mut body = String::new();
    request
        .as_reader()
        .take(MAX_BODY)
        .read_to_string(&mut body)?;
    match (request.method(), request.url()) {
        (Method::Post, "/hook") => {
            hub.handle_hook(id, &serde_json::from_str(&body)?);
            Ok(json!({}))
        }
        (Method::Post, "/limits") => {
            hub.report_limits(id, &serde_json::from_str(&body)?);
            Ok(json!({}))
        }
        (Method::Post, "/context") => {
            hub.report_context(id, &serde_json::from_str(&body)?);
            Ok(json!({}))
        }
        (Method::Post, "/ask") => {
            let decision = hub.ask(id, &serde_json::from_str(&body)?);
            Ok(decision.unwrap_or_else(|| json!({})))
        }
        (Method::Post, "/send") => {
            let message = hub.send(id, serde_json::from_str(&body)?)?;
            Ok(serde_json::to_value(message)?)
        }
        (Method::Post, "/worker") => {
            let text = hub.worker(id, serde_json::from_str(&body)?)?;
            Ok(json!({ "text": text }))
        }
        (Method::Post, "/setup") => {
            let report: Value = serde_json::from_str(&body)?;
            let code = report["code"].as_u64().map(|c| c as u32);
            hub.setup_status(id, code);
            Ok(json!({}))
        }
        (Method::Get, "/agents") => Ok(serde_json::to_value(hub.agents())?),
        _ => Err(anyhow!("unknown route")),
    }
}
