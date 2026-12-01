use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use qd_agent_mcp::{McpHandler, McpToolDescriptor, McpToolResult};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AgentProgress;
use crate::guided_review::PathPage;
use crate::prompt_filter::{
    FilterReceipt, FilterResponse, FilterStatus, MAX_FILTER_BATCH, MAX_REASON_CHARS, MatchPage,
    PromptFilterDraft, PromptFilterMatch,
};
use crate::run_mcp_handler::RunMcpHandler;

/// The fixed catalog, named both in discovery and in the CLI's permission grant.
pub(crate) const PROMPT_FILTER_TOOL_NAMES: &[&str] = &[
    "filter_inventory",
    "filter_mark",
    "filter_unmark",
    "filter_read_matches",
    "filter_finish",
];
/// Progress events kept while the run's reader is busy; older ones are dropped.
const MAX_PROGRESS_ENTRIES: usize = 64;
/// A page's size when the agent names none.
const DEFAULT_PAGE_LIMIT: usize = 256;
/// What an agent should do after a rejected call.
const REPAIR_HINT: &str = "Nothing was changed. Fix every listed issue (use exact paths from filter_inventory, one entry per path, a reason of one short sentence) and resend the whole call.";

/// Owns the run's private filter draft behind the lock every MCP call takes.
pub(crate) struct PromptFilterMcpHandler {
    state: Mutex<FilterHandlerState>,
}

/// All mutable run data shares one lock, endpoint revocation included.
struct FilterHandlerState {
    draft: PromptFilterDraft,
    closed: bool,
    progress: VecDeque<AgentProgress>,
}

/// A tool's answer, and whether it reports a refused call.
struct FilterToolResponse {
    is_error: bool,
    value: Value,
}

/// A page read: both keys optional.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageArguments {
    offset: Option<usize>,
    limit: Option<usize>,
}

/// Matches to add or whose reason to replace.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MarkArguments {
    matches: Vec<WireMatch>,
}

/// One match as the agent writes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireMatch {
    path: String,
    reason: String,
}

/// Paths to remove from the matches.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnmarkArguments {
    paths: Vec<String>,
}

/// Finishing takes no arguments.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FinishArguments {}

impl PromptFilterMcpHandler {
    /// A handler over a fresh draft of the run's candidate paths.
    pub(crate) fn new(run_id: &str, snapshot_id: &str, paths: Vec<String>) -> Self {
        Self {
            state: Mutex::new(FilterHandlerState {
                draft: PromptFilterDraft::new(run_id.into(), snapshot_id.into(), paths),
                closed: false,
                progress: VecDeque::new(),
            }),
        }
    }

    /// A panic while the lock was held closes the run rather than trusting
    /// a draft that may be half changed.
    fn lock(&self) -> Result<MutexGuard<'_, FilterHandlerState>, String> {
        self.state
            .lock()
            .map_err(|_| "The filter state is unavailable.".into())
    }

    /// The finished matches, only for the exact receipt the draft issued.
    pub(crate) fn finished_matches(&self, receipt: &str) -> Result<Vec<PromptFilterMatch>, String> {
        self.lock()?.draft.finished_matches(receipt)
    }
}

impl RunMcpHandler for PromptFilterMcpHandler {
    /// Revokes every later call under the same lock that applies them.
    fn close(&self) {
        if let Ok(mut state) = self.lock() {
            state.closed = true;
        }
    }

    fn drain_progress(&self) -> Vec<AgentProgress> {
        self.lock()
            .map(|mut state| state.progress.drain(..).collect())
            .unwrap_or_default()
    }
}

impl McpHandler for PromptFilterMcpHandler {
    fn tools(&self) -> Vec<McpToolDescriptor> {
        PROMPT_FILTER_TOOL_NAMES
            .iter()
            .map(|name| descriptor(name))
            .collect()
    }

    fn call_tool(&self, name: &str, arguments: Value) -> McpToolResult {
        // Serialize calls and refuse them once the run is closed.
        let result = self.lock().and_then(|mut state| {
            if state.closed {
                return Err("This run is closed; no further filter call is allowed.".into());
            }
            dispatch(&mut state, name, arguments)
        });
        match result {
            Ok(response) => {
                // Claude reads structured data as the text too, so both carry everything.
                let text = response.value.to_string();
                if response.is_error {
                    McpToolResult::failure(text, response.value)
                } else {
                    McpToolResult::success(text, response.value)
                }
            }
            Err(message) => {
                let value = json!({"status":"rejected","issues":[{"code":"invalid_request","message":message}],
                    "repair":"Nothing was changed. Resend the call with exactly the documented arguments."});
                McpToolResult::failure(value.to_string(), value)
            }
        }
    }
}

/// Routes the fixed catalog to the draft; argument shapes are checked first.
fn dispatch(
    state: &mut FilterHandlerState,
    name: &str,
    arguments: Value,
) -> Result<FilterToolResponse, String> {
    let response = match name {
        "filter_inventory" | "filter_read_matches" => {
            let page: PageArguments = decode(arguments)?;
            let offset = page.offset.unwrap_or(0);
            let limit = page.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
            let value = match name {
                "filter_inventory" => inventory_json(&state.draft.inventory(offset, limit)),
                _ => matches_json(&state.draft.matches(offset, limit)),
            };
            return Ok(FilterToolResponse {
                is_error: false,
                value,
            });
        }
        "filter_mark" => {
            let arguments: MarkArguments = decode(arguments)?;
            let entries: Vec<_> = arguments
                .matches
                .into_iter()
                .map(|entry| PromptFilterMatch {
                    path: entry.path,
                    reason: entry.reason,
                })
                .collect();
            state.draft.mark(&entries)
        }
        "filter_unmark" => {
            let arguments: UnmarkArguments = decode(arguments)?;
            state.draft.unmark(&arguments.paths)
        }
        "filter_finish" => {
            let FinishArguments {} = decode(arguments)?;
            state.draft.finish()
        }
        _ => return Err("Unknown filter tool.".into()),
    };

    // Every mutation reports its counts to the app, accepted or not.
    state.progress.push_back(AgentProgress::Filtering {
        matched: response.matched,
        total_files: response.total_files,
    });
    if state.progress.len() > MAX_PROGRESS_ENTRIES {
        state.progress.pop_front();
    }
    Ok(FilterToolResponse {
        is_error: response.status == FilterStatus::Rejected,
        value: response_json(&response),
    })
}

/// Decodes a tool's arguments, refusing missing and unknown keys.
fn decode<T: for<'de> Deserialize<'de>>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|error| error.to_string())
}

/// A mutation's outcome, its issues and what to do next.
fn response_json(response: &FilterResponse) -> Value {
    let next_step = match response.status {
        FilterStatus::Accepted => {
            "Continue judging the candidates; when every file is decided, call filter_finish."
        }
        FilterStatus::Rejected => REPAIR_HINT,
        FilterStatus::Finished => {
            "The filter is sealed. Answer with exactly this validation_receipt and nothing else."
        }
    };
    json!({
        "status":response.status.as_str(),
        "matched":response.matched,
        "total_files":response.total_files,
        "issues":response.issues.iter().map(|issue| json!({"code":issue.code.as_str(),"index":issue.index,"path":issue.path,"message":issue.message})).collect::<Vec<_>>(),
        "issue_count":response.issue_count,
        "validation_receipt":response.receipt.as_ref().map(FilterReceipt::as_str),
        "next_step":next_step,
    })
}

/// A page of candidate paths.
fn inventory_json(page: &PathPage) -> Value {
    json!({"paths":page.paths,"total":page.total,"next_offset":page.next_offset,
        "next_step":"Follow next_offset until it is null to see every candidate path."})
}

/// A page of the current matches.
fn matches_json(page: &MatchPage) -> Value {
    json!({"matches":page.matches.iter().map(|found| json!({"path":found.path,"reason":found.reason})).collect::<Vec<_>>(),
        "total":page.total,"next_offset":page.next_offset})
}

/// The exact tool surface with strict JSON Schemas.
fn descriptor(name: &str) -> McpToolDescriptor {
    let path = json!({"type":"string","minLength":1});
    let page_properties = json!({
        "offset":{"type":"integer","minimum":0},
        "limit":{"type":"integer","minimum":1,"maximum":DEFAULT_PAGE_LIMIT},
    });
    let (description, properties, required) = match name {
        "filter_inventory" => (
            "Read a page of the candidate file paths in inventory order. Optional offset/limit; follow next_offset until null.",
            page_properties,
            json!([]),
        ),
        "filter_read_matches" => (
            "Read a page of the files currently matched, with their reasons, in inventory order. Optional offset/limit; follow next_offset until null.",
            page_properties,
            json!([]),
        ),
        "filter_mark" => (
            "Mark files whose whole change satisfies the reviewer's instruction, each with one short sentence saying why. Marking a matched file again replaces its reason. The call is applied whole or rejected whole with issues to repair.",
            json!({"matches":{"type":"array","minItems":1,"maxItems":MAX_FILTER_BATCH,"items":{
                "type":"object","additionalProperties":false,"required":["path","reason"],
                "properties":{"path":path,"reason":{"type":"string","minLength":1,"maxLength":MAX_REASON_CHARS}}}}}),
            json!(["matches"]),
        ),
        "filter_unmark" => (
            "Remove files from the matches. The call is applied whole or rejected whole with issues to repair.",
            json!({"paths":{"type":"array","minItems":1,"maxItems":MAX_FILTER_BATCH,"items":path}}),
            json!(["paths"]),
        ),
        _ => (
            "Seal the current matches (none is a valid result) and return the validation_receipt to answer with. No mark or unmark is accepted afterwards.",
            json!({}),
            json!([]),
        ),
    };
    McpToolDescriptor {
        name: name.into(),
        description: description.into(),
        input_schema: json!({"type":"object","additionalProperties":false,"required":required,"properties":properties}),
        output_schema: Some(json!({"type":"object"})),
        read_only: matches!(name, "filter_inventory" | "filter_read_matches"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handler() -> PromptFilterMcpHandler {
        PromptFilterMcpHandler::new("run", "snapshot", vec!["a.rs".into(), "b.rs".into()])
    }

    fn call(handler: &PromptFilterMcpHandler, name: &str, arguments: Value) -> FilterToolResponse {
        dispatch(&mut handler.lock().unwrap(), name, arguments).unwrap()
    }

    /// A rejected mark is a failure carrying its issues and the repair hint; the repair is accepted.
    #[test]
    fn rejected_marks_carry_issues_and_a_repair_hint() {
        let handler = handler();
        let rejected = call(
            &handler,
            "filter_mark",
            json!({"matches":[{"path":"c.rs","reason":"Moved."}]}),
        );
        assert!(rejected.is_error);
        assert_eq!(rejected.value["issues"][0]["code"], "unknown_path");
        assert_eq!(rejected.value["next_step"], REPAIR_HINT);
        let accepted = call(
            &handler,
            "filter_mark",
            json!({"matches":[{"path":"a.rs","reason":"Moved."}]}),
        );
        assert!(!accepted.is_error);
        assert_eq!(accepted.value["matched"], 1);
        assert_eq!(
            handler.drain_progress().last(),
            Some(&AgentProgress::Filtering {
                matched: 1,
                total_files: 2
            })
        );
    }

    /// Unknown and missing keys are refused before the draft is touched.
    #[test]
    fn argument_shapes_are_strict() {
        let handler = handler();
        let mut state = handler.lock().unwrap();
        for (name, arguments) in [
            ("filter_mark", json!({"matches":[{"path":"a.rs"}]})),
            (
                "filter_mark",
                json!({"matches":[{"path":"a.rs","reason":"x","extra":1}]}),
            ),
            ("filter_unmark", json!({"paths":["a.rs"],"run_id":"run"})),
            ("filter_finish", json!({"now":true})),
            ("filter_inventory", json!({"cursor":3})),
            ("filter_read_diff", json!({"path":"a.rs"})),
        ] {
            assert!(dispatch(&mut state, name, arguments).is_err(), "{name}");
        }
        assert_eq!(state.draft.matched(), 0);
    }

    /// Finishing returns the receipt, and a closed handler refuses every call.
    #[test]
    fn finish_returns_the_receipt_and_close_revokes() {
        let handler = handler();
        let finished = call(&handler, "filter_finish", json!({}));
        let receipt = finished.value["validation_receipt"].as_str().unwrap();
        assert!(receipt.starts_with("prompt-filter-v1:"));
        assert_eq!(handler.finished_matches(receipt).unwrap(), []);
        handler.close();
        let closed = handler.call_tool("filter_inventory", json!({}));
        assert!(format!("{closed:?}").contains("closed"));
    }

    /// Every descriptor is a strict object schema, and only reads are marked read-only.
    #[test]
    fn descriptors_are_strict() {
        for descriptor in handler().tools() {
            assert_eq!(descriptor.input_schema["additionalProperties"], false);
            assert_eq!(
                descriptor.read_only,
                matches!(
                    descriptor.name.as_str(),
                    "filter_inventory" | "filter_read_matches"
                )
            );
        }
    }
}
