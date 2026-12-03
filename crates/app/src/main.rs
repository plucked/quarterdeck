//! Quarterdeck: a macOS desktop app for reviewing GitHub pull requests.
//!
//! Files:
//! - `launch_app/`: starts gpui and opens the main window where it was last placed.
//! - `main_window.rs`: `MainWindow`, the root view; records the window placement; fades in after the splash.
//! - `startup_splash/`: `StartupSplash`, the intro movie at launch, played while the main window loads.
//! - `app_commands.rs`: app-level actions with their key bindings and menus.
//! - `app_update/`: `AppUpdater`, checks for, downloads and installs new versions.
//! - `brief_view/`: a written brief drawn natively (status, lead, pages of widgets), shared by the Brief pane and the gallery.
//! - `brief_gallery/`: the Brief Gallery window, every brief widget on sample data, for working on their layout.
//! - `avatar_images/`: `AvatarImages` and `Avatar`, people's GitHub avatars, loaded in the background.
//! - `app_settings.rs`: `AppSettings`, the user's preferences shared by every window.
//! - `app_services.rs`: `AppServices`, the GitHub client and cache handed to views.
//! - `controls/`: small reusable components (buttons, checkboxes, option rows, fold chevrons, tooltips, labels) and the option handler helper.
//! - `scrollbar/`: `VerticalScrollbar`, a draggable scrollbar for any scroll container.
//! - `shared_cache.rs`: `SharedCache`, the cache shared between views and background tasks, and the one rule for caching a pull request read from GitHub.
//! - `listed_copy.rs`: `listed_copy`, a list's copy of a known pull request that never undoes a merge or close known here; `copy_after_read`, the same rule for a direct read.
//! - `finishes_here.rs`: `FinishesHere`, the merges and closes done here this session, which a read answering later never undoes.
//! - `fetch_stack.rs`: gets a stack's layers from the cache, and checks them with GitHub.
//! - `word_range_at.rs`: the word around an offset, for double-click selection.
//! - `file_path_parts.rs`: `FilePathParts`, a file path split into its directory and its file name.
//! - `theme/`: the eight color themes, the active one's colors, and the fonts.
//! - `bundled_assets/`: the fonts and icons built into the binary, registered with and served to gpui.
//! - `diff_line_sides.rs`: a diff line's number on the old or new side, and a brief anchor's side as one.
//! - `diff_view/`: per-row diff rendering and the summary bar above the files.
//! - `settings_window/`: the settings window (cmd-,), one page per category.
//! - `display_text/`: values as people read them: dates and ages, sizes, short SHAs, counts with their noun.
//! - `count_as_f32.rs`: `count_as_f32`, a small count as a float for layout arithmetic.
//! - `distinct_repositories.rs`: `distinct_repositories`, repositories each once in the order first seen.
//! - `facet_chips/`: filter chips (pick with a click, hide with ⌥-click), shared by the file tree and the Others tab.
//! - `text_area/`: `TextArea`, a multiline text editor (gpui has none).
//! - `markdown_view/`: `MarkdownView`, renders parsed Markdown (descriptions, comments).
//! - `review_queue/`: the main view, the queue of pull requests awaiting review.
//! - `pull_request_detail/`: `PullRequestDetail`, the selected pull request as a virtualized list.
//! - `checks_panel/`: `ChecksPanel`, the side panel's Checks tab: the shown pull request's CI checks.
//! - `claude_session_picker/`: active Claude sessions and one-way review-note submission.
//! - `ui_state/`: saves and restores what the UI showed across relaunches.
//! - `viewed_mark_sync/`: `ViewedMarkSync`, sends the user's viewed marks to GitHub, queued at app level.

mod app_commands;
mod app_services;
mod app_settings;
mod app_update;
mod avatar_images;
mod brief_gallery;
mod brief_view;
mod bundled_assets;
mod checks_panel;
mod claude_session_picker;
mod controls;
mod count_as_f32;
mod diff_line_sides;
mod diff_view;
mod display_text;
mod distinct_repositories;
mod facet_chips;
mod fetch_stack;
mod file_path_parts;
mod finishes_here;
mod launch_app;
mod listed_copy;
mod main_window;
mod markdown_view;
mod pull_request_detail;
mod review_queue;
mod scrollbar;
mod settings_window;
mod shared_cache;
mod startup_splash;
mod text_area;
mod theme;
mod ui_state;
mod viewed_mark_sync;
mod word_range_at;

fn main() {
    launch_app::launch_app();
}
