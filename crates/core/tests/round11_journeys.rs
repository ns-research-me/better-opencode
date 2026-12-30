//! Round 11 user-journey traces across core -> provider -> permission gate ->
//! tool execution -> transcript. Complements e2e_mock_provider (real HTTP/SSE
//! streaming, read_file round-trip, 429/503 retry) with the approval-gated
//! write journey (deny then allow) and a persisted multi-turn edit journey.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use boc_core::agent::{
    AgentEvent, AgentLoop, AskOutcome, ChatProvider, PermissionGateHook, ToolPermissionGate,
};
use boc_core::permissions::PermissionGate;
use boc_core::tools::ToolRegistry;
use boc_core::{Message, Role, ToolCall};
use serde_json::{json, Value};

struct ScriptedProvider {
    replies: Mutex<VecDeque<Message>>,
    seen: Arc<Mutex<Vec<Vec<Message>>>>,
}

impl ScriptedProvider {
    fn new(replies: Vec<Message>) -> Self {
        Self {
            replies: Mutex::new(replies.into_iter().collect()),
            seen: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

#[async_trait]
impl ChatProvider for ScriptedProvider {
    async fn chat(&self, messages: &[Message], _tools: &[Value]) -> anyhow::Result<Message> {
        self.seen.lock().unwrap().push(messages.to_vec());
        self.replies
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| anyhow::anyhow!("scripted provider exhausted"))
    }
}

fn tool_call_message(name: &str, arguments: Value) -> Message {
    let mut msg = Message::assistant("");
    msg.tool_calls = vec![ToolCall {
        id: "call-journey".into(),
        name: name.into(),
        arguments,
    }];
    msg
}

#[tokio::test]
async fn journey_approval_denies_then_allows_file_write() {
    let root = std::env::temp_dir().join(format!("boc-r11-j1-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let target = root.join("note.txt");

    // Turn A: user asks to write note.txt; the human clicks Deny.
    let asks = Arc::new(Mutex::new(Vec::<String>::new()));
    let a = asks.clone();
    let deny_gate = Arc::new(PermissionGateHook::with_ask(
        PermissionGate::new(),
        move |call| {
            let a = a.clone();
            async move {
                a.lock().unwrap().push(call.name.clone());
                AskOutcome::Deny
            }
        },
    ));
    let provider = ScriptedProvider::new(vec![
        tool_call_message(
            "write_file",
            json!({"path": "note.txt", "content": "denied"}),
        ),
        Message::assistant("Write denied."),
    ]);
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
        .with_system_prompt("You are helpful.");
    let mut events = Vec::new();
    let transcript = agent
        .run_streaming(
            "write note.txt",
            &*deny_gate as &dyn ToolPermissionGate,
            &mut |e| events.push(e),
        )
        .await
        .unwrap();
    assert!(
        !target.exists(),
        "denied write_file must not create the file"
    );
    assert_eq!(asks.lock().unwrap().as_slice(), ["write_file"]);
    assert!(events.iter().any(|e| matches!(
        e,
        AgentEvent::ToolResult { is_error: true, output, .. } if output.contains("denied")
    )));
    assert!(transcript
        .last()
        .is_some_and(|m| m.role == Role::Assistant && m.content == "Write denied."));

    // Turn B: the human clicks Allow once; the same file is written.
    let allow_gate = Arc::new(PermissionGateHook::with_ask(
        PermissionGate::new(),
        |_call| async { AskOutcome::AllowOnce },
    ));
    let provider = ScriptedProvider::new(vec![
        tool_call_message(
            "write_file",
            json!({"path": "note.txt", "content": "approved"}),
        ),
        Message::assistant("Written."),
    ]);
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
        .with_system_prompt("You are helpful.");
    let mut events = Vec::new();
    agent
        .run_streaming(
            "write note.txt",
            &*allow_gate as &dyn ToolPermissionGate,
            &mut |e| events.push(e),
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "approved");
    assert!(events.iter().any(|e| matches!(
        e,
        AgentEvent::ToolResult { is_error: false, output, .. } if output.contains("wrote")
    )));
    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn journey_multi_turn_edit_carries_history_and_updates_file() {
    let root = std::env::temp_dir().join(format!("boc-r11-j2-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let target = root.join("plan.txt");

    // Turn 1 creates the file.
    let provider = ScriptedProvider::new(vec![
        tool_call_message(
            "write_file",
            json!({"path": "plan.txt", "content": "step one\n"}),
        ),
        Message::assistant("Created plan."),
    ]);
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
        .with_system_prompt("You are helpful.");
    // Trusted setup equivalent to existing Allow rules for write/edit.
    let mut rules = PermissionGate::new();
    rules
        .set_rule("write", None, boc_core::permissions::Decision::Allow)
        .unwrap();
    rules
        .set_rule("edit", None, boc_core::permissions::Decision::Allow)
        .unwrap();
    let gate = PermissionGateHook::new(rules);
    let transcript1 = agent
        .run_streaming("create plan", &gate, &mut |_| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "step one\n");

    // Turn 2 resumes the same transcript and edits the file; the provider
    // must see the earlier user/assistant/tool messages.
    let provider = ScriptedProvider::new(vec![
        tool_call_message(
            "edit_file",
            json!({"path": "plan.txt", "old_text": "step one", "new_text": "step one\nstep two"}),
        ),
        Message::assistant("Updated plan."),
    ]);
    let seen = provider.seen.clone();
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
        .with_system_prompt("You are helpful.");
    let mut resumed = transcript1.clone();
    resumed.push(Message::user("add step two"));
    let transcript2 = agent
        .run_messages_streaming(resumed, &gate, &mut |_| {})
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "step one\nstep two\n"
    );
    let first_call = &seen.lock().unwrap()[0];
    assert!(first_call.iter().any(|m| m.content == "create plan"));
    assert!(first_call.iter().any(|m| m.content == "Created plan."));
    assert!(transcript2.len() > transcript1.len());
    std::fs::remove_dir_all(&root).ok();
}
