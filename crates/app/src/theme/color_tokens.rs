use gpui::{Rgba, rgb, rgba};
use qd_syntax::SyntaxKind;

use super::active_theme::active_colors;

/// One function per color of the active theme, named after its role.
macro_rules! color_tokens {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$doc])*
            pub fn $name() -> Rgba {
                active_colors().$name
            }
        )*
    };
}

color_tokens! {
    /// The diff's canvas, behind the file cards.
    background,
    /// The queue sidebar.
    sidebar,
    /// Headers and the side panel.
    panel,
    /// Cards and controls raised above a panel: file headers, chips, buttons.
    surface,
    /// Quiet dividers and card edges.
    border,
    /// Edges that must stand out: inputs, outlined buttons.
    border_strong,
    /// A hovered row or control.
    hover,
    /// The selected row, chip or segment.
    selected,
    text,
    /// Secondary text: metadata, placeholders (6:1 or more).
    muted,
    /// Tertiary text: hints, counts, separators, hunk headers (4.5:1 or more).
    subtle,
    /// Line numbers beside the diff.
    line_number,
    /// Links, primary buttons, focus and progress.
    accent,
    /// Text on an accent background.
    on_accent,
    /// The scrollbar thumb at rest.
    scrollbar_thumb,
    /// The scrollbar thumb while dragged.
    scrollbar_thumb_active,
    /// Background of selected text.
    text_selection,
    /// Tint over the diff lines a comment being written is about.
    comment_range,
    /// Background of code blocks and inline code in rendered Markdown.
    code_background,
    /// Something that worked or is ready: an open pull request, a done review.
    success,
    /// Non-blocking cautions, rate-limit slowdowns and low API budgets (amber).
    warning,
    /// Destructive actions, blockers and errors: delete, close, unmet
    /// requirements, a failure message.
    danger,
    /// Added lines: counts, the added badge, the `+` mark (blue).
    added,
    /// Removed lines: counts, the removed badge, the `-` mark (orange).
    removed,
    /// Background of an added patch line.
    added_background,
    /// Background of a removed patch line.
    removed_background,
    /// Background of the changed words inside an added line.
    added_emphasis,
    /// Background of the changed words inside a removed line.
    removed_emphasis,
    /// Background of the empty side of a split row.
    diff_filler,
    /// Background of a hunk's `@@ … @@` row.
    hunk_background,
    /// File status badge for a renamed file; local notes.
    renamed,
    /// A merged pull request's ring and mark in the sidebar (the palette's
    /// keyword color, GitHub's purple in most themes).
    merged,
    /// Active tab pill background (`mix(surface, accent, 0.12)`).
    pill_active_bg,
    /// Active tab pill border (`mix(border_strong, accent, 0.32)`).
    pill_active_border,
    /// Left-to-right progress fill inside the top bar Refresh pill while syncing (`accent` at 16% opacity).
    refresh_progress_bg,
    /// Warning pill background (`mix(surface, warning, 0.12)`).
    warning_pill_bg,
    /// Warning pill border (`mix(border_strong, warning, 0.38)`).
    warning_pill_border,
    /// Stack card outer border (`mix(border, accent, 0.28)`).
    stack_border,
    /// Stack card header background (`mix(panel, accent, 0.09)`).
    stack_header_bg,
    /// Stack card header bottom border (`mix(border, accent, 0.26)`).
    stack_header_border,
    /// Native GitHub stack row wash inside a mixed stack (`mix(panel, accent, 0.045)`).
    stack_native_bg,
    /// Native GitHub stack row hover fill inside a mixed stack (`mix(hover, accent, 0.08)`).
    stack_native_hover,
    /// Active diff file card outline (`mix(border, accent, 0.62)`).
    active_file_border,
    /// Active diff file header background tint (`mix(surface, accent, 0.07)`).
    active_file_header_bg,
    /// In-progress sidebar row viewed backdrop (`text` at 8% opacity).
    queue_progress_bg,
    /// In-progress selected sidebar row viewed backdrop (`text` at 11% opacity).
    queue_progress_selected_bg,
    /// Fully viewed sidebar row backdrop (`success` at 8% opacity).
    queue_progress_done_bg,
    /// Fully viewed selected sidebar row backdrop (`success` at 11% opacity).
    queue_progress_done_selected_bg,
    /// Softened title color for fully viewed unselected PR rows (`mix(text, muted, 0.30)`).
    queue_viewed_title,
    /// Soft interior row divider inside grouped cards (`border` at 50% opacity).
    card_divider,
    /// Grouped card header strip background (`mix(panel, sidebar, 0.16)`).
    card_header_bg,
    /// Grouped card header bottom border (`border` at 60% opacity).
    card_header_border,
    /// Calm open pull request status dot (`mix(success, muted, 0.48)`).
    open_dot,
    /// Legible draft pull request title (`mix(text, muted, 0.28)`).
    draft_title,
    /// Secondary branch metadata on card surfaces (`mix(muted, subtle, 0.32)`).
    branch_meta,
    /// High-contrast metadata text on selected rows (`text` at 82% opacity).
    selected_meta,
    /// Inline Code search scope pill fill (`mix(panel, accent, 0.14)`).
    scope_code_bg,
    /// Inline Code search scope pill border (`mix(border_strong, accent, 0.35)`).
    scope_code_border,
    /// Active Approve verdict pill fill (`mix(surface, success, 0.16)`).
    verdict_approve_bg,
    /// Active Approve verdict pill border (`mix(border_strong, success, 0.45)`).
    verdict_approve_border,
    /// Active Request changes verdict pill fill (`mix(surface, danger, 0.16)`).
    verdict_changes_bg,
    /// Active Request changes verdict pill border (`mix(border_strong, danger, 0.45)`).
    verdict_changes_border,
    /// Subtle destructive hover tint (`danger` at 15% opacity).
    danger_hover_bg,
}

/// The color of a syntax token of `kind`.
pub fn syntax(kind: SyntaxKind) -> Rgba {
    active_colors().syntax(kind)
}

/// The theme's cold-to-warm color for a folder's relative changed-file count.
pub fn folder_heat(amount: f64) -> Rgba {
    active_colors().folder_heat(amount)
}

/// Text on a `label_colors` background, in every theme.
pub fn on_label() -> Rgba {
    rgb(0xff_ff_ff)
}

/// Small text over the startup movie (its version), in every theme: the
/// movie's background is dark whatever the theme, so this is a fixed,
/// half-transparent white.
pub fn on_splash() -> Rgba {
    rgba(0xff_ff_ff_8c)
}

/// Muted hues that tell repositories apart (each repository keeps one,
/// picked from its name), dark enough for `on_label` text in every theme.
pub fn label_colors() -> [Rgba; 8] {
    [
        rgb(0x3f_6f_c4),
        rgb(0x7d_5b_c2),
        rgb(0x2f_8a_80),
        rgb(0xb0_6a_30),
        rgb(0xb0_4f_83),
        rgb(0x4f_8f_47),
        rgb(0x9a_84_2c),
        rgb(0xb0_51_51),
    ]
}
