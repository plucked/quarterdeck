use std::collections::HashSet;

use gpui::{Entity, Subscription, Task};
use qd_cache::{NoteDestination, NoteId, ReviewNote};

use super::card_reveal::CardReveal;
use super::comment_editor::CommentEditor;
use super::comment_placement::CommentPlacement;
use super::copied_thread_link::CopiedThreadLink;
use super::failed_post_check::FailedPostCheck;
use super::operation_status::OperationStatus;
use super::placed_card::PlacedCard;
use super::review_comments::ReviewComments;
use super::side_panel_tab::SidePanelTab;
use super::single_comment_post::SingleCommentPost;
use crate::claude_session_picker::ClaudeSessionPicker;
use crate::text_area::TextArea;

/// The review side of the detail pane: the comments of the shown files and
/// their cards in the diff, where new comments go (GitHub or local), the
/// comment being written, the side panel's tab and the review summary.
pub struct ReviewPane {
    pub comments: ReviewComments,
    /// The cards shown for the active destination, in placement order.
    pub cards: Vec<PlacedCard>,
    /// What Show in file does for each card, by card index (`None`: nothing
    /// to reveal), worked out with the cards and after a reveal.
    pub card_reveals: Vec<Option<CardReveal>>,
    pub placement: CommentPlacement,
    /// Where new comments go on a single pull request (combined reviews are always local).
    pub destination: NoteDestination,
    pub editor: Option<CommentEditor>,
    pub status: OperationStatus,
    /// An export snapshot; closed whenever notes or scope change.
    pub claude_picker: Option<Entity<ClaudeSessionPicker>>,
    pub tab: SidePanelTab,
    /// The last tab with secondary options, kept while its bubble closes.
    pub options_tab: SidePanelTab,
    /// The GitHub review's summary, while the review tab shows it.
    pub summary_editor: Option<Entity<TextArea>>,
    pub summary_subscription: Option<Subscription>,
    /// Reading GitHub's conversations.
    pub load_task: Option<Task<()>>,
    /// An edit, a deletion or resolving on GitHub.
    pub action_task: Option<Task<()>>,
    /// The review's submission while it runs. Kept apart from `action_task`
    /// and through a file reload, so nothing cancels it halfway: a cancelled
    /// submission would keep the drafts GitHub took, and they would be
    /// posted again.
    pub submission: Option<Task<()>>,
    /// A single comment or reply posted right away (Comment now), while it
    /// runs. Never replaced by another action and kept through a new review
    /// showing, so its request always reports back and no second one starts.
    pub single_post: Option<SingleCommentPost>,
    /// The re-read after a single comment's post failed unclearly, while it
    /// runs; Comment now waits for it.
    pub failed_post_check: Option<FailedPostCheck>,
    /// The re-read after a review submission failed unclearly, while it
    /// runs: Submit waits for it, since GitHub may hold more than it
    /// confirmed and submitting again could post a comment twice.
    pub failed_submission_check: bool,
    /// Single comments kept as drafts for a review that was not shown when
    /// their post failed (another pull request, or this one still loading),
    /// merged into the notes when a load of their scope lands. Kept through
    /// `reset_review`, as the post was.
    pub held_drafts: Vec<ReviewNote>,
    /// The conversation whose link was just copied, while its button says so.
    pub copied_link: Option<CopiedThreadLink>,
    /// The GitHub drafts of the shown revision on lines beyond the patch,
    /// which go to GitHub as comments on their file: worked out with the
    /// cards, read by their "File comment" marks.
    pub file_comment_drafts: HashSet<NoteId>,
}

impl ReviewPane {
    /// Drops the summary's editor and its observer; the review tab makes
    /// them again from the summary held then.
    pub fn drop_summary_editor(&mut self) {
        self.summary_editor = None;
        self.summary_subscription = None;
    }
}

impl Default for ReviewPane {
    fn default() -> Self {
        Self {
            comments: ReviewComments::default(),
            cards: Vec::new(),
            card_reveals: Vec::new(),
            placement: CommentPlacement::default(),
            destination: NoteDestination::GitHub,
            editor: None,
            status: OperationStatus::Idle,
            claude_picker: None,
            tab: SidePanelTab::Files,
            options_tab: SidePanelTab::Files,
            summary_editor: None,
            summary_subscription: None,
            load_task: None,
            action_task: None,
            submission: None,
            single_post: None,
            failed_post_check: None,
            failed_submission_check: false,
            held_drafts: Vec::new(),
            copied_link: None,
            file_comment_drafts: HashSet::new(),
        }
    }
}
