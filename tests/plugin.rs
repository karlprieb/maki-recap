use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use maki_agent::agent::SessionExport;
use maki_agent::session::StoredSession;
use maki_agent::tools::ToolRegistry;
use maki_lua::{PluginError, PluginHost, PluginPermissions, SessionRequest, UiAction};
use maki_providers::Message;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

const PLUGIN_NAME: &str = "maki-recap";
const WAIT: Duration = Duration::from_secs(10);

/// Grants exactly what plugin.toml requests, so a call the manifest does not
/// cover fails here as it would for a user.
fn manifest_permissions(root: &Path) -> PluginPermissions {
    let manifest: toml::Table = std::fs::read_to_string(root.join("plugin.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let granted = manifest["permissions"]
        .as_table()
        .unwrap()
        .iter()
        .filter(|(_, v)| v.as_bool() == Some(true))
        .map(|(k, _)| k.as_str());
    PluginPermissions::from_approved(granted)
}

fn load(opts: Value) -> Result<PluginHost, PluginError> {
    let host = PluginHost::new(Arc::new(ToolRegistry::new())).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let Value::Object(opts) = opts else {
        panic!("opts must be an object")
    };
    host.load_package(
        PLUGIN_NAME,
        root,
        manifest_permissions(root),
        Arc::new(opts),
    )?;
    Ok(host)
}

fn next_action(rx: &mut UnboundedReceiver<UiAction>) -> UiAction {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(action) = rx.try_recv() {
            return action;
        }
        assert!(
            Instant::now() < deadline,
            "the plugin sent nothing to the UI"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Runs `/recap`, answers the focused-session and transcript requests the way
/// the UI would, and returns the flash the plugin ends with.
fn recap_flash(export: impl FnOnce(&str) -> Result<SessionExport, String>) -> String {
    let mut host = load(json!({})).unwrap();
    let mut rx = host.take_ui_action_rx().unwrap();
    let session = StoredSession::new("prov/model", "/tmp");
    let sid = session.id.to_string();
    host.event_handle().run_command(
        Arc::from(PLUGIN_NAME),
        Arc::from("/recap"),
        String::new(),
        0,
    );
    let mut export = Some(export);
    loop {
        match next_action(&mut rx) {
            UiAction::Session {
                req: SessionRequest::Current,
                reply_tx,
            } => reply_tx.send(Ok(json!(sid))).unwrap(),
            UiAction::ExportSession { id, reply_tx } => {
                assert_eq!(id.to_string(), sid);
                let reply = export.take().expect("transcript read twice")(&sid);
                let _ = reply_tx.send(reply);
            }
            UiAction::Flash(msg) => return msg,
            _ => {}
        }
    }
}

fn export_with(messages: Vec<Message>) -> impl FnOnce(&str) -> Result<SessionExport, String> {
    move |_| {
        let mut session = StoredSession::new("prov/model", "/tmp");
        for m in messages {
            session.push_message(m);
        }
        Ok(SessionExport::stored(session))
    }
}

#[test]
fn loads_with_manifest_permissions_and_registers_recap() {
    let host = load(json!({ "idle_minutes": 10, "model": "session", "thinking": "low" })).unwrap();
    let commands = host.command_reader().load().commands.clone();
    assert!(
        commands.iter().any(|c| &*c.name == "/recap"),
        "/recap missing"
    );
}

#[test]
fn rejects_bad_options() {
    for opts in [
        json!({ "idle_minutes": 0 }),
        json!({ "idle_minutes": "5" }),
        json!({ "idle_minute": 5 }),
    ] {
        assert!(load(opts.clone()).is_err(), "accepted {opts}");
    }
}

#[test]
fn recap_reports_a_transcript_read_error() {
    let flash = recap_flash(|_| Err("disk gone".into()));
    assert_eq!(flash, "recap: disk gone");
}

#[test]
fn recap_without_text_says_so() {
    let flash = recap_flash(export_with(vec![Message::synthetic("hidden nudge".into())]));
    assert_eq!(flash, "recap: nothing to summarize yet");
}

/// Outside a live chat session `maki.agent.session` refuses, which proves the
/// transcript reached generation through the granted permissions.
#[test]
fn recap_with_text_asks_the_agent() {
    let flash = recap_flash(export_with(vec![Message::user("fix the login bug".into())]));
    assert!(flash.starts_with("recap: session not live"), "got: {flash}");
}
