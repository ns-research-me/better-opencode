//! The `question` tool (round 218, OpenCode parity row 30):
//! the model pauses mid-turn and asks the user one or more
//! structured questions — a short header, the question text,
//! labelled options, optionally multiple selections — and a
//! free-form custom answer is available unless the model
//! sets OpenCode's `custom: false` (round 352; default
//! true), which restricts answers to the listed labels.
//! Dismissing the form cancels the question either way; the
//! tool result says so and the model continues without an
//! answer (it is never answered on the user's behalf: no
//! `--yes`, queue drain or permission answer fills it in).
//!
//! The tool is *registered by the caller*, not built in:
//! only a surface with a human present can answer (the
//! desktop modal, an interactive CLI terminal), so
//! [`crate::tools::ToolRegistry::with_builtins`] does not
//! include it and subagent children — who have nobody to
//! ask — never get it. It declares itself read-only
//! (asking mutates nothing), so plan mode offers it: a
//! plan that needs a decision can ask instead of guessing.
//! The permission gate defaults it to `allow` (the prompt
//! *is* the user interaction; asking permission to ask
//! would double-prompt), and a persisted rule or a custom
//! agent's `permission: { question: deny }` still refuses
//! it before it runs.

use crate::tools::{Tool, ToolContext};
use anyhow::anyhow;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;

/// Most questions one call may ask (OpenCode batches a few;
/// a wall of questions is a form, not a clarification).
pub const MAX_QUESTIONS: usize = 4;
/// Options per question: at least a real choice, at most a
/// list a human can scan.
pub const MIN_OPTIONS: usize = 2;
pub const MAX_OPTIONS: usize = 8;
pub const MAX_HEADER_CHARS: usize = 30;
pub const MAX_QUESTION_CHARS: usize = 1_000;
pub const MAX_LABEL_CHARS: usize = 80;
pub const MAX_DESCRIPTION_CHARS: usize = 300;
pub const MAX_ANSWER_CHARS: usize = 500;

/// One selectable choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

/// One structured question for the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserQuestion {
    pub header: String,
    pub question: String,
    pub options: Vec<QuestionOption>,
    #[serde(default)]
    pub multiple: bool,
    /// Round 352: OpenCode's `custom` (default true) —
    /// whether a free-form custom answer is allowed.
    /// `false` restricts answers to the listed labels
    /// (enforced in [`validate_answers`], so a surface
    /// that still offers a custom field cannot smuggle
    /// one through); dismissing still cancels. Skipped
    /// when true so the shell's question payload stays
    /// byte-identical for the default shape.
    #[serde(default = "default_custom", skip_serializing_if = "is_true")]
    pub custom: bool,
}

fn default_custom() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// The user's answers: one entry per question, each a list
/// of chosen option labels and/or a custom free-form answer
/// (exactly one entry unless the question is `multiple`).
pub type QuestionAnswers = Vec<Vec<String>>;

/// Answer callback: given the validated questions, resolve
/// to the user's answers, or `None` when the user dismissed
/// the form (cancelled — never a guessed answer).
pub type QuestionFn = dyn Fn(Vec<UserQuestion>) -> Pin<Box<dyn Future<Output = Option<QuestionAnswers>> + Send>>
    + Send
    + Sync;

fn clean_text(value: &str, what: &str, max_chars: usize) -> anyhow::Result<String> {
    let text = value.trim();
    if text.is_empty() {
        return Err(anyhow!("question tool: {what} must not be empty"));
    }
    if text.chars().count() > max_chars {
        return Err(anyhow!(
            "question tool: {what} is too long (max {max_chars} characters)"
        ));
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err(anyhow!(
            "question tool: {what} must not contain control characters"
        ));
    }
    Ok(text.to_string())
}

fn req_text(
    obj: &serde_json::Map<String, Value>,
    key: &str,
    what: &str,
    max: usize,
) -> anyhow::Result<String> {
    match obj.get(key) {
        Some(Value::String(s)) => clean_text(s, what, max),
        Some(_) => Err(anyhow!("question tool: {what} must be a string")),
        None => Err(anyhow!("question tool: {what} is required")),
    }
}

/// Parse and strictly validate `question` tool arguments.
/// Unknown keys, wrong types, duplicate labels and
/// out-of-range counts refuse by name — a malformed
/// question is a model error to correct, never a form
/// rendered half-guessed.
pub fn parse_questions(args: &Value) -> anyhow::Result<Vec<UserQuestion>> {
    let obj = args
        .as_object()
        .ok_or_else(|| anyhow!("question tool: arguments must be an object"))?;
    for key in obj.keys() {
        if key != "questions" {
            return Err(anyhow!(
                "question tool: unknown argument '{key}' (only 'questions' is accepted)"
            ));
        }
    }
    let list = obj
        .get("questions")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("question tool: 'questions' must be an array"))?;
    if list.is_empty() || list.len() > MAX_QUESTIONS {
        return Err(anyhow!(
            "question tool: ask between 1 and {MAX_QUESTIONS} questions, got {}",
            list.len()
        ));
    }
    let mut questions = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        let what = format!("questions[{index}]");
        let q = item
            .as_object()
            .ok_or_else(|| anyhow!("question tool: {what} must be an object"))?;
        for key in q.keys() {
            if !matches!(
                key.as_str(),
                "header" | "question" | "options" | "multiple" | "custom"
            ) {
                return Err(anyhow!(
                    "question tool: unknown key '{key}' in {what} (header, question, options, multiple, custom)"
                ));
            }
        }
        let header = req_text(q, "header", &format!("{what}.header"), MAX_HEADER_CHARS)?;
        let question = req_text(
            q,
            "question",
            &format!("{what}.question"),
            MAX_QUESTION_CHARS,
        )?;
        let multiple = match q.get("multiple") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                return Err(anyhow!(
                    "question tool: {what}.multiple must be true or false"
                ))
            }
        };
        // Round 352: `custom` defaults true; junk refuses
        // by name, never silently re-enables free-form.
        let custom = match q.get("custom") {
            None => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                return Err(anyhow!(
                    "question tool: {what}.custom must be true or false"
                ))
            }
        };
        let raw_options = q
            .get("options")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("question tool: {what}.options must be an array"))?;
        if raw_options.len() < MIN_OPTIONS || raw_options.len() > MAX_OPTIONS {
            return Err(anyhow!(
                "question tool: {what} needs between {MIN_OPTIONS} and {MAX_OPTIONS} options, got {}",
                raw_options.len()
            ));
        }
        let mut options = Vec::with_capacity(raw_options.len());
        for (opt_index, raw) in raw_options.iter().enumerate() {
            let owhat = format!("{what}.options[{opt_index}]");
            let o = raw
                .as_object()
                .ok_or_else(|| anyhow!("question tool: {owhat} must be an object"))?;
            for key in o.keys() {
                if !matches!(key.as_str(), "label" | "description") {
                    return Err(anyhow!(
                        "question tool: unknown key '{key}' in {owhat} (label, description)"
                    ));
                }
            }
            let label = req_text(o, "label", &format!("{owhat}.label"), MAX_LABEL_CHARS)?;
            if options
                .iter()
                .any(|seen: &QuestionOption| seen.label.eq_ignore_ascii_case(&label))
            {
                return Err(anyhow!(
                    "question tool: {what} has duplicate option label {label:?}"
                ));
            }
            let description = match o.get("description") {
                None => String::new(),
                Some(Value::String(s)) if s.trim().is_empty() => String::new(),
                Some(Value::String(s)) => {
                    clean_text(s, &format!("{owhat}.description"), MAX_DESCRIPTION_CHARS)?
                }
                Some(_) => {
                    return Err(anyhow!(
                        "question tool: {owhat}.description must be a string"
                    ))
                }
            };
            options.push(QuestionOption { label, description });
        }
        questions.push(UserQuestion {
            header,
            question,
            options,
            multiple,
            custom,
        });
    }
    Ok(questions)
}

/// Validate answers against the questions they claim to
/// answer (the desktop shell checks this before unblocking
/// the turn, so a stale or malformed UI reply can never
/// become a fabricated answer). Custom free-form entries
/// are allowed alongside option labels.
pub fn validate_answers(
    questions: &[UserQuestion],
    answers: &QuestionAnswers,
) -> anyhow::Result<()> {
    if answers.len() != questions.len() {
        return Err(anyhow!(
            "question answers: expected {} answer(s), got {}",
            questions.len(),
            answers.len()
        ));
    }
    for (question, answer) in questions.iter().zip(answers) {
        if answer.is_empty() {
            return Err(anyhow!(
                "question answers: '{}' has no answer",
                question.header
            ));
        }
        if !question.multiple && answer.len() != 1 {
            return Err(anyhow!(
                "question answers: '{}' takes one answer, got {}",
                question.header,
                answer.len()
            ));
        }
        if answer.len() > question.options.len() + 1 {
            return Err(anyhow!(
                "question answers: '{}' has too many answers",
                question.header
            ));
        }
        let mut seen: Vec<String> = Vec::new();
        for entry in answer {
            let entry = clean_text(entry, "answer", MAX_ANSWER_CHARS)?;
            // Round 352: `custom: false` means labels only.
            // The refusal names the header, never the entry.
            if !question.custom
                && !question
                    .options
                    .iter()
                    .any(|option| option.label.eq_ignore_ascii_case(&entry))
            {
                return Err(anyhow!(
                    "question answers: '{}' does not allow a custom answer (custom: false); pick a listed option",
                    question.header
                ));
            }
            if seen.iter().any(|s| s.eq_ignore_ascii_case(&entry)) {
                return Err(anyhow!(
                    "question answers: '{}' repeats an answer",
                    question.header
                ));
            }
            seen.push(entry);
        }
    }
    Ok(())
}

/// The tool result the model reads: answers keyed by header,
/// as JSON so labels/custom text survive verbatim.
pub fn format_answers(questions: &[UserQuestion], answers: &QuestionAnswers) -> String {
    let entries: Vec<Value> = questions
        .iter()
        .zip(answers)
        .map(|(q, a)| json!({ "header": q.header, "answers": a }))
        .collect();
    format!(
        "User answered:\n{}",
        serde_json::to_string_pretty(&json!({ "answers": entries }))
            .unwrap_or_else(|_| "{}".to_string())
    )
}

/// The `question` tool, bound to one surface's answer
/// callback (desktop modal / interactive terminal).
pub struct QuestionTool {
    ask: Box<QuestionFn>,
}

impl QuestionTool {
    pub fn new<F, Fut>(ask: F) -> Self
    where
        F: Fn(Vec<UserQuestion>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Option<QuestionAnswers>> + Send + 'static,
    {
        Self {
            ask: Box::new(move |questions| Box::pin(ask(questions))),
        }
    }
}

#[async_trait]
impl Tool for QuestionTool {
    fn name(&self) -> &str {
        "question"
    }
    fn read_only(&self) -> bool {
        // Asking mutates nothing; plan mode may ask too.
        true
    }
    fn description(&self) -> &str {
        "Ask the user one or more structured questions during the task and wait for their answers. \
         Use it for preferences, requirements, or a decision between approaches instead of guessing. \
         Each question has a short header, the question text, and 2-8 labelled options; \
         set multiple=true to allow several selections. The user can type a custom answer \
         unless custom=false restricts answers to the listed options, \
         and may dismiss the form either way, which cancels the question."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "questions": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MAX_QUESTIONS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "header": {"type": "string", "description": "Short label for the question (max 30 chars)"},
                            "question": {"type": "string", "description": "The question to ask"},
                            "options": {
                                "type": "array",
                                "minItems": MIN_OPTIONS,
                                "maxItems": MAX_OPTIONS,
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "label": {"type": "string", "description": "Choice label"},
                                        "description": {"type": "string", "description": "What choosing this means"}
                                    },
                                    "required": ["label"]
                                }
                            },
                            "multiple": {"type": "boolean", "description": "Allow selecting more than one option"},
                            "custom": {"type": "boolean", "description": "Allow typing a custom answer (default true); false restricts answers to the listed options"}
                        },
                        "required": ["header", "question", "options"]
                    }
                }
            },
            "required": ["questions"]
        })
    }
    async fn execute(&self, _ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        let questions = parse_questions(args)?;
        match (self.ask)(questions.clone()).await {
            Some(answers) => {
                validate_answers(&questions, &answers)?;
                Ok(format_answers(&questions, &answers))
            }
            None => Err(anyhow!(
                "question dismissed by the user (cancelled); no answer was given — continue without it or ask in prose"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_args() -> Value {
        json!({
            "questions": [
                {
                    "header": "API shape",
                    "question": "Breaking change or compatibility layer?",
                    "options": [
                        {"label": "Breaking", "description": "Cleaner, breaks callers"},
                        {"label": "Compat layer"}
                    ]
                },
                {
                    "header": "Targets",
                    "question": "Which platforms?",
                    "multiple": true,
                    "options": [
                        {"label": "Windows"},
                        {"label": "Linux"},
                        {"label": "macOS"}
                    ]
                }
            ]
        })
    }

    #[test]
    fn parse_valid_questions() {
        let questions = parse_questions(&valid_args()).unwrap();
        assert_eq!(questions.len(), 2);
        assert_eq!(questions[0].header, "API shape");
        assert!(!questions[0].multiple);
        assert!(questions[1].multiple);
        assert_eq!(questions[0].options[1].description, "");
    }

    #[test]
    fn parse_refuses_malformed_questions_by_name() {
        for (args, needle) in [
            (json!({}), "'questions' must be an array"),
            (
                json!({"questions": [], "extra": 1}),
                "unknown argument 'extra'",
            ),
            (json!({"questions": []}), "between 1 and 4"),
            (
                json!({"questions": [{"header": "H", "question": "Q?", "options": [{"label": "Only"}]}]}),
                "between 2 and 8 options",
            ),
            (
                json!({"questions": [{"header": "H", "question": "Q?", "bogus": 1,
                    "options": [{"label": "A"}, {"label": "B"}]}]}),
                "unknown key 'bogus'",
            ),
            (
                json!({"questions": [{"header": "H", "question": "Q?",
                    "options": [{"label": "A"}, {"label": "a"}]}]}),
                "duplicate option label",
            ),
            (
                json!({"questions": [{"header": " ", "question": "Q?",
                    "options": [{"label": "A"}, {"label": "B"}]}]}),
                "header must not be empty",
            ),
            (
                json!({"questions": [{"header": "H", "question": "Q?", "multiple": "yes",
                    "options": [{"label": "A"}, {"label": "B"}]}]}),
                "multiple must be true or false",
            ),
        ] {
            let err = parse_questions(&args).unwrap_err().to_string();
            assert!(err.contains(needle), "{err} should contain {needle}");
        }
    }

    #[test]
    fn custom_defaults_true_and_false_restricts_to_labels() {
        // Round 352: unset/`true` keep the standing shape;
        // `false` parses, serializes (the shell payload
        // names it), and validate_answers refuses a
        // free-form entry without echoing it.
        let questions = parse_questions(&valid_args()).unwrap();
        assert!(questions.iter().all(|q| q.custom));
        let payload = serde_json::to_value(&questions[0]).unwrap();
        assert!(payload.get("custom").is_none(), "{payload}");

        let mut args = valid_args();
        args["questions"][0]["custom"] = json!(false);
        let questions = parse_questions(&args).unwrap();
        assert!(!questions[0].custom);
        assert_eq!(
            serde_json::to_value(&questions[0]).unwrap()["custom"],
            json!(false)
        );
        validate_answers(
            &questions,
            &vec![vec!["breaking".to_string()], vec!["Linux".to_string()]],
        )
        .unwrap();
        let err = validate_answers(
            &questions,
            &vec![
                vec!["sekrit free-form".to_string()],
                vec!["Linux".to_string()],
            ],
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("does not allow a custom answer"), "{err}");
        assert!(!err.contains("sekrit"), "{err}");

        let mut junk = valid_args();
        junk["questions"][0]["custom"] = json!("no");
        let err = parse_questions(&junk).unwrap_err().to_string();
        assert!(err.contains("custom must be true or false"), "{err}");
    }

    #[test]
    fn answers_validate_against_questions() {
        let questions = parse_questions(&valid_args()).unwrap();
        // Labels + a custom free-form entry are fine.
        validate_answers(
            &questions,
            &vec![
                vec!["Compat layer".to_string()],
                vec!["Windows".to_string(), "FreeBSD too".to_string()],
            ],
        )
        .unwrap();
        for (answers, needle) in [
            (vec![vec!["Breaking".to_string()]], "expected 2"),
            (vec![vec![], vec!["Windows".to_string()]], "has no answer"),
            (
                vec![
                    vec!["Breaking".to_string(), "Compat layer".to_string()],
                    vec!["Windows".to_string()],
                ],
                "takes one answer",
            ),
            (
                vec![
                    vec!["Breaking".to_string()],
                    vec!["Windows".to_string(), "windows".to_string()],
                ],
                "repeats an answer",
            ),
        ] {
            let err = validate_answers(&questions, &answers)
                .unwrap_err()
                .to_string();
            assert!(err.contains(needle), "{err} should contain {needle}");
        }
    }

    #[tokio::test]
    async fn tool_returns_answers_and_dismissal_is_an_error_not_a_guess() {
        let ctx = ToolContext::new("/tmp");
        let tool = QuestionTool::new(|questions: Vec<UserQuestion>| async move {
            assert_eq!(questions.len(), 2);
            Some(vec![
                vec!["Breaking".to_string()],
                vec!["Linux".to_string(), "macOS".to_string()],
            ])
        });
        assert!(tool.read_only());
        assert_eq!(tool.name(), "question");
        let out = tool.execute(&ctx, &valid_args()).await.unwrap();
        assert!(out.contains("User answered:"), "{out}");
        assert!(out.contains("\"Breaking\""), "{out}");
        assert!(out.contains("\"API shape\""), "{out}");

        let dismissed = QuestionTool::new(|_q: Vec<UserQuestion>| async { None });
        let err = dismissed
            .execute(&ctx, &valid_args())
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("dismissed"), "{err}");
        assert!(err.contains("no answer was given"), "{err}");

        // A handler returning answers that do not fit the
        // questions is refused, never passed to the model.
        let broken = QuestionTool::new(|_q: Vec<UserQuestion>| async {
            Some(vec![vec!["Breaking".to_string()]])
        });
        assert!(broken.execute(&ctx, &valid_args()).await.is_err());
    }
}
