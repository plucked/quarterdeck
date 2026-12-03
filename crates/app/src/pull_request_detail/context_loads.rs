use std::collections::HashMap;
use std::ops::Range;

use gpui::Task;
use qd_diff::RevealedLines;

use super::diff_line_ref::DiffLineRef;
use crate::diff_view::FileTextLoad;

/// The file texts being fetched to reveal lines around hunks, by file
/// index, with the lines asked for meanwhile, the tasks fetching them and
/// coloring the grown diffs, and the line Show in file scrolls to after. Dropping a task cancels it, so a new pull
/// request starts clean.
#[derive(Default)]
pub struct ContextLoads {
    loads: HashMap<usize, FileTextLoad>,
    /// Lines clicked open while the file's text is on its way.
    waiting: HashMap<usize, RevealedLines>,
    fetch_tasks: HashMap<usize, Task<()>>,
    syntax_tasks: HashMap<usize, Task<()>>,
    /// The line Show in file scrolls to once its file shows the lines
    /// revealed for it (at once, or when the text arrives).
    scroll_after_reveal: Option<DiffLineRef>,
}

impl ContextLoads {
    /// How fetching file `file`'s text stands; `None` when idle or done.
    pub fn load_of(&self, file: usize) -> Option<&FileTextLoad> {
        self.loads.get(&file)
    }

    /// Records that file `file`'s text is being fetched by `task`, to reveal `lines`.
    pub fn start(&mut self, file: usize, lines: Range<u32>, task: Task<()>) {
        self.loads.insert(file, FileTextLoad::Loading);
        self.waiting.insert(file, RevealedLines::default());
        self.reveal_when_loaded(file, lines);
        self.fetch_tasks.insert(file, task);
    }

    /// Adds `lines` to what file `file` reveals once its text arrives.
    pub fn reveal_when_loaded(&mut self, file: usize, lines: Range<u32>) {
        self.waiting.entry(file).or_default().reveal(lines);
    }

    /// Records that file `file`'s text arrived; the lines asked for meanwhile.
    pub fn finish(&mut self, file: usize) -> RevealedLines {
        self.loads.remove(&file);
        self.waiting.remove(&file).unwrap_or_default()
    }

    /// Records why file `file`'s text cannot be shown; the lines asked for are dropped.
    pub fn fail(&mut self, file: usize, message: impl Into<gpui::SharedString>) {
        self.waiting.remove(&file);
        self.take_scroll_after_reveal(file);
        self.loads
            .insert(file, FileTextLoad::Failed(message.into()));
    }

    /// Scrolls to `line` once its file shows the lines revealed for it,
    /// replacing an earlier wish.
    pub fn scroll_after_reveal(&mut self, line: DiffLineRef) {
        self.scroll_after_reveal = Some(line);
    }

    /// The line to scroll to now that file `file` shows its revealed lines,
    /// taken (asked once).
    pub fn take_scroll_after_reveal(&mut self, file: usize) -> Option<DiffLineRef> {
        self.scroll_after_reveal.take_if(|line| line.file == file)
    }

    /// Keeps the task coloring file `file`'s grown diff, replacing an older one.
    pub fn color_with(&mut self, file: usize, task: Task<()>) {
        self.syntax_tasks.insert(file, task);
    }
}
