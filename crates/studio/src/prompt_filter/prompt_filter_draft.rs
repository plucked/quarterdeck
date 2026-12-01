use std::collections::{BTreeMap, HashMap, HashSet};

use crate::guided_review::{CanonicalDigest, PathPage};

use super::{
    FilterIssue, FilterIssueCode, FilterReceipt, FilterResponse, FilterStatus, MAX_FILTER_BATCH,
    MAX_REASON_CHARS, MatchPage, PromptFilterMatch,
};

/// The version of this contract, the receipt's prefix and the digest's domain.
const CONTRACT_VERSION: &str = "prompt-filter-v1";
/// The most issues a rejected call returns; `issue_count` still counts all.
const MAX_RETURNED_ISSUES: usize = 64;
/// Unicode's bidirectional controls (embeddings, overrides, isolates and
/// marks), which can make a shown reason read other than its text.
const BIDI_CONTROLS: [char; 12] = [
    '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}',
    '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}',
];
/// The most matches one page returns.
const MAX_MATCH_PAGE_ENTRIES: usize = 256;
/// The most path and reason text one match page carries; a page always holds
/// at least one match.
const MAX_MATCH_PAGE_BYTES: usize = 64 * 1024;

/// A run-owned prompt filter over the run's frozen candidate files: the
/// agent marks the files whose change satisfies the reviewer's instruction,
/// each with a reason, then finishes. Every call is checked whole and
/// applied whole or not at all. Its caller serializes access.
pub struct PromptFilterDraft {
    run_id: String,
    snapshot_id: String,
    paths: Vec<String>,
    positions: HashMap<String, usize>,
    /// Reasons by inventory position, so matches read in inventory order.
    matches: BTreeMap<usize, String>,
    receipt: Option<FilterReceipt>,
}

impl PromptFilterDraft {
    /// Freezes the candidate paths, keeping the first of any repeated path.
    pub fn new(run_id: String, snapshot_id: String, paths: Vec<String>) -> Self {
        let mut positions = HashMap::new();
        let mut frozen = Vec::new();
        for path in paths {
            if positions.contains_key(&path) {
                continue;
            }
            positions.insert(path.clone(), frozen.len());
            frozen.push(path);
        }
        Self {
            run_id,
            snapshot_id,
            paths: frozen,
            positions,
            matches: BTreeMap::new(),
            receipt: None,
        }
    }

    /// How many files match now.
    pub fn matched(&self) -> usize {
        self.matches.len()
    }

    /// How many candidate files the run judges.
    pub fn total_files(&self) -> usize {
        self.paths.len()
    }

    /// A page of candidate paths in inventory order.
    pub fn inventory(&self, offset: usize, limit: usize) -> PathPage {
        PathPage::from_paths(self.paths.iter().map(String::as_str), offset, limit)
    }

    /// Adds each entry as a match or replaces its reason. Rejected whole when
    /// the filter is finished, the batch is empty or too large, or any entry
    /// names an unknown or repeated path or has an empty or overlong reason.
    pub fn mark(&mut self, entries: &[PromptFilterMatch]) -> FilterResponse {
        // Whole-call problems come first: nothing else is worth checking then.
        if let Some(issue) = self.batch_issue(entries.len()) {
            return self.rejected(vec![issue]);
        }

        // Check every entry, collecting each independent problem for one repair.
        let mut issues = Vec::new();
        let mut accepted = Vec::new();
        let mut seen = HashSet::new();
        for (index, entry) in entries.iter().enumerate() {
            let position = self.entry_position(index, &entry.path, &mut seen, &mut issues);
            let reason = checked_reason(index, entry, &mut issues);
            if let (Some(position), Some(reason)) = (position, reason) {
                accepted.push((position, reason));
            }
        }
        if !issues.is_empty() {
            return self.rejected(issues);
        }

        // Every entry is valid: apply them all.
        self.matches.extend(accepted);
        self.accepted()
    }

    /// Removes each path from the matches (a candidate that is not matched is
    /// left as it is). Rejected whole when the filter is finished, the batch
    /// is empty or too large, or any path is unknown or repeated.
    pub fn unmark(&mut self, paths: &[String]) -> FilterResponse {
        if let Some(issue) = self.batch_issue(paths.len()) {
            return self.rejected(vec![issue]);
        }
        let mut issues = Vec::new();
        let mut positions = Vec::new();
        let mut seen = HashSet::new();
        for (index, path) in paths.iter().enumerate() {
            if let Some(position) = self.entry_position(index, path, &mut seen, &mut issues) {
                positions.push(position);
            }
        }
        if !issues.is_empty() {
            return self.rejected(issues);
        }
        for position in positions {
            self.matches.remove(&position);
        }
        self.accepted()
    }

    /// A page of the current matches in inventory order.
    pub fn matches(&self, offset: usize, limit: usize) -> MatchPage {
        let mut page = Vec::new();
        let mut bytes = 0_usize;
        for (&position, reason) in self
            .matches
            .iter()
            .skip(offset)
            .take(limit.clamp(1, MAX_MATCH_PAGE_ENTRIES))
        {
            let path = &self.paths[position];
            let entry_bytes = path.len() + reason.len();
            if !page.is_empty() && bytes + entry_bytes > MAX_MATCH_PAGE_BYTES {
                break;
            }
            bytes += entry_bytes;
            page.push(PromptFilterMatch {
                path: path.clone(),
                reason: reason.clone(),
            });
        }
        let next = offset.saturating_add(page.len());
        MatchPage {
            matches: page,
            total: self.matches.len(),
            next_offset: (next < self.matches.len()).then_some(next),
        }
    }

    /// Seals the matches (zero matches is a valid result) and issues the
    /// receipt; finishing again returns the same receipt, so an uncertain
    /// call can be retried.
    pub fn finish(&mut self) -> FilterResponse {
        if self.receipt.is_none() {
            self.receipt = Some(self.readiness_receipt());
        }
        FilterResponse {
            status: FilterStatus::Finished,
            receipt: self.receipt.clone(),
            ..self.accepted()
        }
    }

    /// The finished matches in inventory order, only for this draft's exact receipt.
    pub fn finished_matches(&self, receipt: &str) -> Result<Vec<PromptFilterMatch>, String> {
        let Some(finished) = &self.receipt else {
            return Err("The agent did not finish the filter.".into());
        };
        if finished.as_str() != receipt {
            return Err("The completion's receipt does not match the finished filter.".into());
        }
        Ok(self
            .matches
            .iter()
            .map(|(&position, reason)| PromptFilterMatch {
                path: self.paths[position].clone(),
                reason: reason.clone(),
            })
            .collect())
    }

    /// The issue that rejects a whole call before its entries are read, if any.
    fn batch_issue(&self, entries: usize) -> Option<FilterIssue> {
        match (self.receipt.is_some(), entries) {
            (true, _) => Some(FilterIssue::whole_call(
                FilterIssueCode::AlreadyFinished,
                "The filter is finished; its matches no longer change. Answer with the receipt filter_finish returned.",
            )),
            (false, 0) => Some(FilterIssue::whole_call(
                FilterIssueCode::EmptyBatch,
                "Send at least one entry.",
            )),
            (false, count) if count > MAX_FILTER_BATCH => Some(FilterIssue::whole_call(
                FilterIssueCode::TooManyEntries,
                format!("Send at most {MAX_FILTER_BATCH} entries per call; split the batch."),
            )),
            (false, _) => None,
        }
    }

    /// The inventory position of an entry's path, or the issue that it is
    /// unknown or repeated within the call.
    fn entry_position(
        &self,
        index: usize,
        path: &str,
        seen: &mut HashSet<usize>,
        issues: &mut Vec<FilterIssue>,
    ) -> Option<usize> {
        let Some(&position) = self.positions.get(path) else {
            issues.push(FilterIssue::entry(
                FilterIssueCode::UnknownPath,
                index,
                path,
                "This path is not a candidate file; use an exact path from filter_inventory.",
            ));
            return None;
        };
        if !seen.insert(position) {
            issues.push(FilterIssue::entry(
                FilterIssueCode::DuplicatePath,
                index,
                path,
                "This path appears more than once in the call; send it once.",
            ));
            return None;
        }
        Some(position)
    }

    /// The digest over everything the finished filter means.
    fn readiness_receipt(&self) -> FilterReceipt {
        let mut digest = CanonicalDigest::new(CONTRACT_VERSION);
        digest.text(&self.run_id);
        digest.text(&self.snapshot_id);
        digest.number(u64::try_from(self.paths.len()).unwrap_or(u64::MAX));
        for path in &self.paths {
            digest.text(path);
        }
        digest.number(u64::try_from(self.matches.len()).unwrap_or(u64::MAX));
        for (&position, reason) in &self.matches {
            digest.text(&self.paths[position]);
            digest.text(reason);
        }
        FilterReceipt::new(CONTRACT_VERSION, &digest.finish())
    }

    /// A rejection carrying a bounded sample of its issues; nothing changed.
    fn rejected(&self, issues: Vec<FilterIssue>) -> FilterResponse {
        let issue_count = issues.len();
        FilterResponse {
            status: FilterStatus::Rejected,
            issues: issues.into_iter().take(MAX_RETURNED_ISSUES).collect(),
            issue_count,
            matched: self.matched(),
            total_files: self.total_files(),
            receipt: None,
        }
    }

    /// An acceptance with the current counts.
    fn accepted(&self) -> FilterResponse {
        FilterResponse {
            status: FilterStatus::Accepted,
            issues: Vec::new(),
            issue_count: 0,
            matched: self.matched(),
            total_files: self.total_files(),
            receipt: None,
        }
    }
}

/// The entry's reason with its whitespace collapsed to single spaces and
/// other control characters and bidirectional controls removed (the app
/// shows it as one line of plain text), or the issue that what is left is
/// empty or longer than `MAX_REASON_CHARS`.
fn checked_reason(
    index: usize,
    entry: &PromptFilterMatch,
    issues: &mut Vec<FilterIssue>,
) -> Option<String> {
    let shown: String = entry
        .reason
        .chars()
        .filter(|character| {
            character.is_whitespace()
                || !(character.is_control() || BIDI_CONTROLS.contains(character))
        })
        .collect();
    let reason = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = reason.chars().count();
    match (reason.is_empty(), length > MAX_REASON_CHARS) {
        (true, _) => {
            issues.push(FilterIssue::entry(
                FilterIssueCode::EmptyReason,
                index,
                &entry.path,
                "Give one short sentence saying why this file matches.",
            ));
            None
        }
        (false, true) => {
            issues.push(FilterIssue::entry(
                FilterIssueCode::ReasonTooLong,
                index,
                &entry.path,
                format!("The reason has {length} characters; keep it to {MAX_REASON_CHARS}."),
            ));
            None
        }
        (false, false) => Some(reason),
    }
}
