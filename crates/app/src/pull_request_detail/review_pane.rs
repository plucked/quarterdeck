use gpui::{Entity, Subscription, Task};
use qd_cache::NoteDestination;

use super::comment_editor::CommentEditor;
use super::comment_placement::CommentPlacement;
use super::copied_thread_link::CopiedThreadLink;
use super::operation_status::OperationStatus;
use super::placed_card::PlacedCard;
use super::review_comments::ReviewComments;
use super::side_panel_tab::SidePanelTab;
use crate::claude_session_picker::ClaudeSessionPicker;
use crate::text_area::TextArea;

/// The review side of the detail pane: the comments of the shown files and
/// their cards in the diff, where new comments go (GitHub or local), the
/// comment being written, the side panel's tab and the review summary.
pub struct ReviewPane {
    pub comments: ReviewComments,
    /// The cards shown for the active destination, in placement order.
    pub cards: Vec<PlacedCard>,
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
    /// The conversation whose link was just copied, while its button says so.
    pub copied_link: Option<CopiedThreadLink>,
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
            copied_link: None,
        }
    }
}
