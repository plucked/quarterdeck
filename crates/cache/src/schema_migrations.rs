use anyhow::{Context as _, Result, bail};
use rusqlite::Connection;

/// The schema history, append-only: entry `n` (0-based) moves `PRAGMA
/// user_version` from `n` to `n + 1`. Every value has its own typed column,
/// so a model change is a new entry here.
const SCHEMA_MIGRATIONS: &[&str] = &[
    r"
    CREATE TABLE pull_requests (
        id          INTEGER PRIMARY KEY,
        repo        TEXT    NOT NULL,
        number      INTEGER NOT NULL,
        updated_at  TEXT    NOT NULL,
        fetched_at  INTEGER NOT NULL,
        data        TEXT    NOT NULL
    );
    CREATE UNIQUE INDEX pull_requests_repo_number ON pull_requests (repo, number);

    -- Ordered membership of pull requests in named lists.
    CREATE TABLE pr_lists (
        list_key  TEXT    NOT NULL,
        pr_id     INTEGER NOT NULL REFERENCES pull_requests (id) ON DELETE CASCADE,
        position  INTEGER NOT NULL,
        PRIMARY KEY (list_key, pr_id)
    );

    -- Changed files, valid only for the pull request's `updated_at` they were fetched at.
    CREATE TABLE pr_files (
        pr_id       INTEGER PRIMARY KEY REFERENCES pull_requests (id) ON DELETE CASCADE,
        updated_at  TEXT    NOT NULL,
        data        TEXT    NOT NULL
    );
",
    r"
    -- UI state restored after a relaunch. Each table holds at most one row (id = 1).
    CREATE TABLE window_placement (
        id      INTEGER PRIMARY KEY CHECK (id = 1),
        mode    TEXT    NOT NULL CHECK (mode IN ('windowed', 'maximized', 'fullscreen')),
        x       REAL    NOT NULL,
        y       REAL    NOT NULL,
        width   REAL    NOT NULL CHECK (width > 0),
        height  REAL    NOT NULL CHECK (height > 0)
    );

    CREATE TABLE review_queue_view (
        id                    INTEGER PRIMARY KEY CHECK (id = 1),
        -- No foreign key: the pull request may have left the cache; the app falls back.
        selected_pr_id        INTEGER,
        detail_scroll_offset  REAL    NOT NULL
    );
",
    r"
    -- Cached GitHub data moves to typed columns. The cache is discarded rather
    -- than converted: the next refresh fetches it again. UI state is kept.
    DROP TABLE pr_files;
    DROP TABLE pr_lists;
    DROP TABLE pull_requests;

    CREATE TABLE pull_requests (
        id                 INTEGER PRIMARY KEY,
        repo_owner         TEXT    NOT NULL,
        repo_name          TEXT    NOT NULL,
        number             INTEGER NOT NULL CHECK (number > 0),
        title              TEXT    NOT NULL,
        body               TEXT,
        author_login       TEXT    NOT NULL,
        author_avatar_url  TEXT    NOT NULL,
        html_url           TEXT    NOT NULL,
        draft              INTEGER NOT NULL CHECK (draft IN (0, 1)),
        created_at         TEXT    NOT NULL,
        updated_at         TEXT    NOT NULL,
        fetched_at         INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX pull_requests_repo_number
        ON pull_requests (repo_owner, repo_name, number);

    -- Ordered membership of pull requests in named lists.
    CREATE TABLE pr_lists (
        list_key  TEXT    NOT NULL,
        pr_id     INTEGER NOT NULL REFERENCES pull_requests (id) ON DELETE CASCADE,
        position  INTEGER NOT NULL,
        PRIMARY KEY (list_key, pr_id)
    );

    -- A pull request's changed files, valid only for the `updated_at` they were fetched at.
    CREATE TABLE pr_file_sets (
        pr_id       INTEGER PRIMARY KEY REFERENCES pull_requests (id) ON DELETE CASCADE,
        updated_at  TEXT    NOT NULL
    );

    CREATE TABLE pr_files (
        pr_id      INTEGER NOT NULL REFERENCES pr_file_sets (pr_id) ON DELETE CASCADE,
        position   INTEGER NOT NULL,
        filename   TEXT    NOT NULL,
        -- GitHub's value as sent (added, removed, modified, renamed, ...); not
        -- checked, so a status GitHub adds later still caches.
        status     TEXT    NOT NULL,
        additions  INTEGER NOT NULL CHECK (additions >= 0),
        deletions  INTEGER NOT NULL CHECK (deletions >= 0),
        patch      TEXT,
        PRIMARY KEY (pr_id, position)
    );
",
    r"
    -- The path before a rename, for files GitHub reports as renamed.
    ALTER TABLE pr_files ADD COLUMN previous_filename TEXT;

    -- How file diffs are shown. One row (id = 1).
    CREATE TABLE diff_view_settings (
        id          INTEGER PRIMARY KEY CHECK (id = 1),
        layout      TEXT    NOT NULL CHECK (layout IN ('unified', 'split')),
        highlight   TEXT    NOT NULL CHECK (highlight IN ('lines', 'words', 'characters')),
        whitespace  TEXT    NOT NULL CHECK (whitespace IN ('show', 'ignore')),
        wrapping    TEXT    NOT NULL CHECK (wrapping IN ('wrap', 'scroll'))
    );

    -- Files the user marked as viewed, per pull request. The fingerprint is
    -- of the file's patch when marked: a different patch means the file
    -- changed and is no longer viewed. No foreign key: the cached pull
    -- request may be refetched or dropped; the mark is the user's.
    CREATE TABLE viewed_files (
        pr_id              INTEGER NOT NULL,
        filename           TEXT    NOT NULL,
        patch_fingerprint  INTEGER NOT NULL,
        PRIMARY KEY (pr_id, filename)
    );
",
    r"
    -- The detail pane's scroll is kept as the row at its top plus the offset
    -- into it, which restores without knowing row heights. A pixel offset
    -- cannot be converted, so saved positions start again at the top.
    ALTER TABLE review_queue_view
        ADD COLUMN detail_scroll_row INTEGER NOT NULL DEFAULT 0 CHECK (detail_scroll_row >= 0);
    ALTER TABLE review_queue_view
        ADD COLUMN detail_scroll_row_offset REAL NOT NULL DEFAULT 0;
    ALTER TABLE review_queue_view DROP COLUMN detail_scroll_offset;
",
    r"
    -- The display the window was on, so it reopens there; its bounds are
    -- relative to that display. NULL for placements saved before this.
    ALTER TABLE window_placement ADD COLUMN display_uuid TEXT;
",
    r"
    -- File sets record the commits they were fetched for and the tag of the
    -- pull request response that reported them, so a changed updated_at (a
    -- comment) is checked with one free conditional request instead of a
    -- refetch; last_used_at drives cleanup. Existing sets lack the commits
    -- and may be cut off at the first 100 files, so they are refetched.
    DELETE FROM pr_file_sets;
    ALTER TABLE pr_file_sets ADD COLUMN head_sha TEXT NOT NULL DEFAULT '';
    ALTER TABLE pr_file_sets ADD COLUMN base_sha TEXT NOT NULL DEFAULT '';
    ALTER TABLE pr_file_sets ADD COLUMN revision_etag TEXT;
    ALTER TABLE pr_file_sets ADD COLUMN last_used_at INTEGER NOT NULL DEFAULT 0;

    -- How long unused cached GitHub data is kept. One row (id = 1).
    CREATE TABLE cache_settings (
        id         INTEGER PRIMARY KEY CHECK (id = 1),
        ttl_hours  INTEGER NOT NULL CHECK (ttl_hours IN (6, 24, 72, 168))
    );
",
    r"
    -- How the review pane is laid out and filtered. One row (id = 1).
    CREATE TABLE review_layout (
        id                 INTEGER PRIMARY KEY CHECK (id = 1),
        file_tree_visible  INTEGER NOT NULL CHECK (file_tree_visible IN (0, 1)),
        hide_viewed        INTEGER NOT NULL CHECK (hide_viewed IN (0, 1)),
        hide_tests         INTEGER NOT NULL CHECK (hide_tests IN (0, 1)),
        hide_generated     INTEGER NOT NULL CHECK (hide_generated IN (0, 1))
    );
",
    r"
    -- Where a cached pull request sits in its stack (from GraphQL); all NULL
    -- for a standalone one.
    ALTER TABLE pull_requests ADD COLUMN stack_number INTEGER CHECK (stack_number > 0);
    ALTER TABLE pull_requests ADD COLUMN stack_position INTEGER CHECK (stack_position > 0);
    ALTER TABLE pull_requests ADD COLUMN stack_size INTEGER CHECK (stack_size > 0);
    ALTER TABLE pull_requests ADD COLUMN stack_base_ref TEXT;

    -- A stack with its layers, bottom first, and the tag of the response.
    CREATE TABLE pr_stacks (
        repo_owner    TEXT    NOT NULL,
        repo_name     TEXT    NOT NULL,
        number        INTEGER NOT NULL CHECK (number > 0),
        base_ref      TEXT    NOT NULL,
        is_open       INTEGER NOT NULL CHECK (is_open IN (0, 1)),
        etag          TEXT,
        last_used_at  INTEGER NOT NULL,
        PRIMARY KEY (repo_owner, repo_name, number)
    );

    CREATE TABLE pr_stack_layers (
        repo_owner    TEXT    NOT NULL,
        repo_name     TEXT    NOT NULL,
        stack_number  INTEGER NOT NULL,
        position      INTEGER NOT NULL CHECK (position >= 0),
        -- The pulls API id, not the search id of pull_requests.id.
        pr_id         INTEGER NOT NULL,
        pr_number     INTEGER NOT NULL CHECK (pr_number > 0),
        title         TEXT    NOT NULL,
        is_open       INTEGER NOT NULL CHECK (is_open IN (0, 1)),
        is_draft      INTEGER NOT NULL CHECK (is_draft IN (0, 1)),
        is_merged     INTEGER NOT NULL CHECK (is_merged IN (0, 1)),
        html_url      TEXT    NOT NULL,
        head_ref      TEXT    NOT NULL,
        head_sha      TEXT    NOT NULL,
        base_ref      TEXT    NOT NULL,
        base_sha      TEXT    NOT NULL,
        author_login  TEXT    NOT NULL,
        PRIMARY KEY (repo_owner, repo_name, stack_number, position),
        FOREIGN KEY (repo_owner, repo_name, stack_number)
            REFERENCES pr_stacks (repo_owner, repo_name, number) ON DELETE CASCADE
    );

    -- The changed files between two commits (a combined stack diff). Commits
    -- never change, so a set never goes stale; last_used_at drives cleanup.
    CREATE TABLE compare_file_sets (
        repo_owner    TEXT    NOT NULL,
        repo_name     TEXT    NOT NULL,
        base_sha      TEXT    NOT NULL,
        head_sha      TEXT    NOT NULL,
        last_used_at  INTEGER NOT NULL,
        PRIMARY KEY (repo_owner, repo_name, base_sha, head_sha)
    );

    CREATE TABLE compare_files (
        repo_owner         TEXT    NOT NULL,
        repo_name          TEXT    NOT NULL,
        base_sha           TEXT    NOT NULL,
        head_sha           TEXT    NOT NULL,
        position           INTEGER NOT NULL,
        filename           TEXT    NOT NULL,
        previous_filename  TEXT,
        status             TEXT    NOT NULL,
        additions          INTEGER NOT NULL CHECK (additions >= 0),
        deletions          INTEGER NOT NULL CHECK (deletions >= 0),
        patch              TEXT,
        PRIMARY KEY (repo_owner, repo_name, base_sha, head_sha, position),
        FOREIGN KEY (repo_owner, repo_name, base_sha, head_sha)
            REFERENCES compare_file_sets (repo_owner, repo_name, base_sha, head_sha) ON DELETE CASCADE
    );

    -- Viewed marks of a combined stack review, per range of layers (by the
    -- numbers of its first and last pull request). Like viewed_files, the
    -- fingerprint of a different patch means the file changed.
    CREATE TABLE combined_viewed_files (
        repo_owner         TEXT    NOT NULL,
        repo_name          TEXT    NOT NULL,
        first_number       INTEGER NOT NULL CHECK (first_number > 0),
        last_number        INTEGER NOT NULL CHECK (last_number > 0),
        filename           TEXT    NOT NULL,
        patch_fingerprint  INTEGER NOT NULL,
        PRIMARY KEY (repo_owner, repo_name, first_number, last_number, filename)
    );

    -- The queue's tab, and how stacks are reviewed.
    ALTER TABLE review_queue_view ADD COLUMN queue_tab TEXT NOT NULL DEFAULT 'authored'
        CHECK (queue_tab IN ('authored', 'review_requested'));
    ALTER TABLE review_layout ADD COLUMN stack_review TEXT NOT NULL DEFAULT 'layer'
        CHECK (stack_review IN ('layer', 'combined'));
",
    r"
    -- Whether files moved or copied without changes are hidden.
    ALTER TABLE review_layout ADD COLUMN hide_unchanged_moves INTEGER NOT NULL DEFAULT 0
        CHECK (hide_unchanged_moves IN (0, 1));
",
    r"
    -- The kind filter can hide code too (an option-click on Code). The
    -- other hide_* columns keep their kinds: tests, generated, moved.
    ALTER TABLE review_layout ADD COLUMN hide_code INTEGER NOT NULL DEFAULT 0
        CHECK (hide_code IN (0, 1));
",
    r"
    -- The widths the user dragged the queue sidebar and the review pane's
    -- side panel to, in pixels. One row (id = 1).
    CREATE TABLE panel_widths (
        id                INTEGER PRIMARY KEY CHECK (id = 1),
        sidebar_width     REAL    NOT NULL CHECK (sidebar_width > 0),
        side_panel_width  REAL    NOT NULL CHECK (side_panel_width > 0)
    );
",
    r"
    -- The user's review comments: local notes (for an agent) and drafts of
    -- GitHub comments, kept until submitted. A note belongs to a pull
    -- request (pr_id) or to a combined range of stack layers (repo and the
    -- first and last layer's numbers). It sits on a line (side, line, and
    -- start_line for several lines) or replies to a GitHub thread
    -- (reply_to_thread, its node id). No foreign keys: the cached pull
    -- request may be gone; the user's notes stay.
    CREATE TABLE review_notes (
        id               INTEGER PRIMARY KEY,
        destination      TEXT    NOT NULL CHECK (destination IN ('local', 'github')),
        pr_id            INTEGER,
        repo_owner       TEXT,
        repo_name        TEXT,
        first_number     INTEGER,
        last_number      INTEGER,
        path             TEXT    NOT NULL,
        side             TEXT    CHECK (side IN ('old', 'new')),
        line             INTEGER CHECK (line > 0),
        start_line       INTEGER CHECK (start_line > 0),
        reply_to_thread  TEXT,
        body             TEXT    NOT NULL,
        created_at       INTEGER NOT NULL,
        updated_at       INTEGER NOT NULL,
        CHECK ((pr_id IS NULL) <> (repo_owner IS NULL)),
        CHECK ((line IS NULL) = (reply_to_thread IS NOT NULL)),
        CHECK ((line IS NULL) = (side IS NULL))
    );
    CREATE INDEX review_notes_pull_request ON review_notes (pr_id);

    -- The verdict and summary of a GitHub review being written, per pull request.
    CREATE TABLE review_summaries (
        pr_id  INTEGER PRIMARY KEY,
        event  TEXT    NOT NULL CHECK (event IN ('comment', 'approve', 'request_changes')),
        body   TEXT    NOT NULL
    );
",
    r"
    -- Where new review comments go: GitHub drafts or local notes.
    ALTER TABLE review_layout ADD COLUMN comment_destination TEXT NOT NULL DEFAULT 'github'
        CHECK (comment_destination IN ('local', 'github'));
",
    r"
    -- Whether the queue sidebar shows (1) or is hidden (0).
    ALTER TABLE review_queue_view ADD COLUMN sidebar_visible INTEGER NOT NULL DEFAULT 1
        CHECK (sidebar_visible IN (0, 1));
",
    r"
    -- The sidebar groups the user folded: repositories, and stacks by number.
    CREATE TABLE folded_repositories (
        repo_owner  TEXT NOT NULL,
        repo_name   TEXT NOT NULL,
        PRIMARY KEY (repo_owner, repo_name)
    );
    CREATE TABLE folded_stacks (
        repo_owner    TEXT    NOT NULL,
        repo_name     TEXT    NOT NULL,
        stack_number  INTEGER NOT NULL CHECK (stack_number > 0),
        PRIMARY KEY (repo_owner, repo_name, stack_number)
    );
",
    r"
    -- The color theme picked in Settings → Appearance (one row).
    CREATE TABLE appearance_settings (
        id           INTEGER PRIMARY KEY CHECK (id = 1),
        color_theme  TEXT    NOT NULL CHECK (color_theme IN (
            'ledger', 'vellum', 'overcast', 'signal', 'graphite', 'tide', 'lantern', 'beacon'
        ))
    );
",
    r"
    -- Each changed file's blob SHA after the change (full from the files
    -- API, abbreviated from a whole diff); NULL for rows cached before.
    ALTER TABLE pr_files ADD COLUMN sha TEXT;
    ALTER TABLE compare_files ADD COLUMN sha TEXT;
    -- Whole file contents by blob SHA, for the lines around a diff's hunks.
    -- Content addressed: a row never goes stale, it only expires unused.
    CREATE TABLE file_texts (
        blob_sha      TEXT    PRIMARY KEY CHECK (length(blob_sha) = 40),
        text          TEXT    NOT NULL,
        last_used_at  INTEGER NOT NULL
    );
",
    r"
    -- Changed files cached without blob SHAs keep none while their commits
    -- stay, so their texts could never be found in file_texts. Drop them
    -- (their files go too, ON DELETE CASCADE); the next view fetches them
    -- with SHAs. Viewed marks and notes are kept.
    DELETE FROM pr_file_sets;
    DELETE FROM compare_file_sets;
",
    r"
    -- The labels of cached pull requests, in GitHub's order.
    CREATE TABLE pr_labels (
        pr_id     INTEGER NOT NULL REFERENCES pull_requests (id) ON DELETE CASCADE,
        position  INTEGER NOT NULL CHECK (position >= 0),
        name      TEXT    NOT NULL,
        color     TEXT    NOT NULL,
        PRIMARY KEY (pr_id, position)
    );

    -- The repositories whose other open pull requests the Others tab lists (a preference).
    CREATE TABLE watched_repositories (
        repo_owner  TEXT    NOT NULL,
        repo_name   TEXT    NOT NULL,
        position    INTEGER NOT NULL CHECK (position >= 0),
        PRIMARY KEY (repo_owner, repo_name)
    );

    -- The Others tab's filter of one repository (UI state).
    CREATE TABLE others_filters (
        repo_owner            TEXT    NOT NULL,
        repo_name             TEXT    NOT NULL,
        hide_drafts           INTEGER NOT NULL CHECK (hide_drafts IN (0, 1)),
        hide_review_requests  INTEGER NOT NULL CHECK (hide_review_requests IN (0, 1)),
        updated_within        TEXT    NOT NULL CHECK (updated_within IN ('any', 'week', 'month')),
        PRIMARY KEY (repo_owner, repo_name)
    );
    CREATE TABLE others_filter_chips (
        repo_owner  TEXT NOT NULL,
        repo_name   TEXT NOT NULL,
        facet       TEXT NOT NULL CHECK (facet IN ('label', 'author')),
        value       TEXT NOT NULL,
        choice      TEXT NOT NULL CHECK (choice IN ('only', 'hidden')),
        PRIMARY KEY (repo_owner, repo_name, facet, value),
        FOREIGN KEY (repo_owner, repo_name)
            REFERENCES others_filters (repo_owner, repo_name) ON DELETE CASCADE
    );

    -- The queue's tab gains Others: the column is re-made with the wider CHECK, its value kept.
    CREATE TEMP TABLE saved_queue_tab AS SELECT id, queue_tab FROM review_queue_view;
    ALTER TABLE review_queue_view DROP COLUMN queue_tab;
    ALTER TABLE review_queue_view ADD COLUMN queue_tab TEXT NOT NULL DEFAULT 'authored'
        CHECK (queue_tab IN ('authored', 'review_requested', 'others'));
    UPDATE review_queue_view SET queue_tab =
        (SELECT queue_tab FROM saved_queue_tab WHERE saved_queue_tab.id = review_queue_view.id);
    DROP TABLE saved_queue_tab;
",
    r"
    -- AI-written briefs: user data (paid for), never expired, kept when the
    -- cache is cleared. The latest brief per review scope: a pull request
    -- (pr_id), or a combined range of stack layers (repo + layer numbers).
    CREATE TABLE briefs (
        id              INTEGER PRIMARY KEY,
        pr_id           INTEGER,
        repo_owner      TEXT,
        repo_name       TEXT,
        first_number    INTEGER,
        last_number     INTEGER,
        repository      TEXT    NOT NULL,
        number          INTEGER NOT NULL,
        url             TEXT    NOT NULL,
        subject         TEXT    NOT NULL,
        head_sha        TEXT,
        reader          TEXT    NOT NULL CHECK (reader IN ('expert', 'overview', 'newcomer')),
        code_access     TEXT    NOT NULL CHECK (code_access IN ('workspace', 'diff_only')),
        diff_only_reason TEXT,
        prompt          TEXT    NOT NULL,
        lead            TEXT    NOT NULL,
        cost_usd        REAL,
        session_id      TEXT,
        model           TEXT,
        duration_ms     INTEGER NOT NULL CHECK (duration_ms >= 0),
        written_at      INTEGER NOT NULL,
        CHECK ((pr_id IS NOT NULL AND repo_owner IS NULL AND repo_name IS NULL
                    AND first_number IS NULL AND last_number IS NULL)
            OR (pr_id IS NULL AND repo_owner IS NOT NULL AND repo_name IS NOT NULL
                    AND first_number IS NOT NULL AND last_number IS NOT NULL)),
        CHECK ((code_access = 'diff_only') = (diff_only_reason IS NOT NULL))
    );
    CREATE UNIQUE INDEX briefs_by_pull_request ON briefs (pr_id) WHERE pr_id IS NOT NULL;
    CREATE UNIQUE INDEX briefs_by_range ON briefs (repo_owner, repo_name, first_number, last_number)
        WHERE pr_id IS NULL;

    CREATE TABLE brief_layers (
        brief_id  INTEGER NOT NULL REFERENCES briefs (id) ON DELETE CASCADE,
        position  INTEGER NOT NULL CHECK (position >= 0),
        number    INTEGER NOT NULL,
        title     TEXT    NOT NULL,
        PRIMARY KEY (brief_id, position)
    );
    CREATE TABLE brief_pages (
        brief_id  INTEGER NOT NULL REFERENCES briefs (id) ON DELETE CASCADE,
        position  INTEGER NOT NULL CHECK (position >= 0),
        title     TEXT    NOT NULL,
        summary   TEXT    NOT NULL,
        PRIMARY KEY (brief_id, position)
    );
    -- One row per widget, numbered across the brief; the fields every kind
    -- shares here, the rest in the tables below.
    CREATE TABLE brief_widgets (
        brief_id       INTEGER NOT NULL REFERENCES briefs (id) ON DELETE CASCADE,
        position       INTEGER NOT NULL CHECK (position >= 0),
        page_position  INTEGER NOT NULL CHECK (page_position >= 0),
        kind           TEXT    NOT NULL CHECK (kind IN ('section', 'callout', 'code_excerpt',
                           'code_compare', 'table', 'trace', 'scope', 'tour', 'graph', 'sequence')),
        title          TEXT,
        body           TEXT,
        tone           TEXT CHECK (tone IS NULL OR tone IN ('note', 'constraint', 'verdict', 'evidence')),
        PRIMARY KEY (brief_id, position)
    );
    CREATE TABLE brief_anchors (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        slot             TEXT    NOT NULL CHECK (slot IN ('excerpt', 'before', 'after')),
        path             TEXT    NOT NULL,
        side             TEXT    NOT NULL CHECK (side IN ('base', 'head')),
        first_line       INTEGER NOT NULL CHECK (first_line > 0),
        last_line        INTEGER NOT NULL CHECK (last_line >= first_line),
        PRIMARY KEY (brief_id, widget_position, slot),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_table_columns (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        position         INTEGER NOT NULL CHECK (position >= 0),
        name             TEXT    NOT NULL,
        PRIMARY KEY (brief_id, widget_position, position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_table_cells (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        row_position     INTEGER NOT NULL CHECK (row_position >= 0),
        column_position  INTEGER NOT NULL CHECK (column_position >= 0),
        text             TEXT    NOT NULL,
        PRIMARY KEY (brief_id, widget_position, row_position, column_position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_scope_items (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        list             TEXT    NOT NULL CHECK (list IN ('changes', 'unchanged', 'mechanical')),
        position         INTEGER NOT NULL CHECK (position >= 0),
        text             TEXT    NOT NULL,
        PRIMARY KEY (brief_id, widget_position, list, position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    -- Anchors of steps, boxes and messages: path, side, first and last line; all NULL for none.
    CREATE TABLE brief_tour_steps (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        position         INTEGER NOT NULL CHECK (position >= 0),
        title            TEXT    NOT NULL,
        explanation      TEXT    NOT NULL,
        weight           TEXT    NOT NULL CHECK (weight IN ('core', 'supporting', 'mechanical')),
        anchor_path      TEXT,
        anchor_side      TEXT CHECK (anchor_side IS NULL OR anchor_side IN ('base', 'head')),
        anchor_first     INTEGER,
        anchor_last      INTEGER,
        PRIMARY KEY (brief_id, widget_position, position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_graph_groups (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        position         INTEGER NOT NULL CHECK (position >= 0),
        label            TEXT    NOT NULL,
        PRIMARY KEY (brief_id, widget_position, position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_graph_nodes (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        position         INTEGER NOT NULL CHECK (position >= 0),
        label            TEXT    NOT NULL,
        detail           TEXT    NOT NULL,
        role             TEXT    NOT NULL CHECK (role IN ('actor', 'owner', 'transport', 'store',
                             'constraint', 'external')),
        group_position   INTEGER,
        change           TEXT    NOT NULL CHECK (change IN ('same', 'added', 'removed')),
        anchor_path      TEXT,
        anchor_side      TEXT CHECK (anchor_side IS NULL OR anchor_side IN ('base', 'head')),
        anchor_first     INTEGER,
        anchor_last      INTEGER,
        PRIMARY KEY (brief_id, widget_position, position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_graph_edges (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        position         INTEGER NOT NULL CHECK (position >= 0),
        from_position    INTEGER NOT NULL,
        to_position      INTEGER NOT NULL,
        label            TEXT    NOT NULL,
        style            TEXT    NOT NULL CHECK (style IN ('control', 'data', 'async', 'optional')),
        change           TEXT    NOT NULL CHECK (change IN ('same', 'added', 'removed')),
        PRIMARY KEY (brief_id, widget_position, position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_sequence_lanes (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        position         INTEGER NOT NULL CHECK (position >= 0),
        label            TEXT    NOT NULL,
        role             TEXT    NOT NULL CHECK (role IN ('actor', 'owner', 'transport', 'store',
                             'constraint', 'external')),
        PRIMARY KEY (brief_id, widget_position, position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_sequence_messages (
        brief_id         INTEGER NOT NULL,
        widget_position  INTEGER NOT NULL,
        position         INTEGER NOT NULL CHECK (position >= 0),
        from_lane        INTEGER NOT NULL,
        to_lane          INTEGER NOT NULL,
        label            TEXT    NOT NULL,
        style            TEXT    NOT NULL CHECK (style IN ('call', 'reply', 'async')),
        note             TEXT,
        anchor_path      TEXT,
        anchor_side      TEXT CHECK (anchor_side IS NULL OR anchor_side IN ('base', 'head')),
        anchor_first     INTEGER,
        anchor_last      INTEGER,
        PRIMARY KEY (brief_id, widget_position, position),
        FOREIGN KEY (brief_id, widget_position)
            REFERENCES brief_widgets (brief_id, position) ON DELETE CASCADE
    );
    CREATE TABLE brief_rejected (
        brief_id  INTEGER NOT NULL REFERENCES briefs (id) ON DELETE CASCADE,
        position  INTEGER NOT NULL CHECK (position >= 0),
        widget    TEXT    NOT NULL,
        reason    TEXT    NOT NULL,
        PRIMARY KEY (brief_id, position)
    );
    CREATE TABLE brief_tool_calls (
        brief_id  INTEGER NOT NULL REFERENCES briefs (id) ON DELETE CASCADE,
        position  INTEGER NOT NULL CHECK (position >= 0),
        tool      TEXT    NOT NULL,
        input     TEXT    NOT NULL,
        PRIMARY KEY (brief_id, position)
    );
",
    r"
    -- The branches a pull request comes from and goes into (NULL until GraphQL answered).
    ALTER TABLE pull_requests ADD COLUMN head_ref TEXT;
    ALTER TABLE pull_requests ADD COLUMN base_ref TEXT;

    -- Rules hiding pull requests from every queue tab by branch name: a preference.
    CREATE TABLE hidden_branch_rules (
        position  INTEGER PRIMARY KEY CHECK (position >= 0),
        pattern   TEXT    NOT NULL CHECK (pattern <> ''),
        side      TEXT    NOT NULL CHECK (side IN ('head', 'base', 'either'))
    );
",
    r"
    -- The viewer's latest submitted review (NULL: none, or not known yet).
    ALTER TABLE pull_requests ADD COLUMN viewer_review TEXT
        CHECK (viewer_review IN ('approved', 'changes_requested', 'commented', 'dismissed'));

    -- Cached pull requests are looked up again (branches and review come together).
    UPDATE pull_requests SET head_ref = NULL, base_ref = NULL;
",
    r"
    -- Optional folder colors based on changed-file counts, enabled by default.
    ALTER TABLE appearance_settings ADD COLUMN folder_heatmap INTEGER NOT NULL DEFAULT 1
        CHECK (folder_heatmap IN (0, 1));
",
    r"
    -- Paid-for review plans belong to UI state and survive cache cleanup.
    CREATE TABLE smart_filters (
        id INTEGER PRIMARY KEY,
        pr_id INTEGER,
        repo_owner TEXT,
        repo_name TEXT,
        first_number INTEGER,
        last_number INTEGER,
        head_sha TEXT NOT NULL,
        base_sha TEXT,
        generated_at INTEGER NOT NULL,
        CHECK ((pr_id IS NOT NULL AND repo_owner IS NULL AND repo_name IS NULL
                    AND first_number IS NULL AND last_number IS NULL)
            OR (pr_id IS NULL AND repo_owner IS NOT NULL AND repo_name IS NOT NULL
                    AND first_number IS NOT NULL AND last_number IS NOT NULL))
    );
    CREATE UNIQUE INDEX smart_filters_by_pr ON smart_filters (pr_id) WHERE pr_id IS NOT NULL;
    CREATE UNIQUE INDEX smart_filters_by_range
        ON smart_filters (repo_owner, repo_name, first_number, last_number) WHERE pr_id IS NULL;
    CREATE TABLE smart_buckets (
        filter_id INTEGER NOT NULL REFERENCES smart_filters (id) ON DELETE CASCADE,
        order_id INTEGER NOT NULL CHECK (order_id > 0),
        label TEXT NOT NULL,
        description TEXT NOT NULL,
        suggest_viewed INTEGER NOT NULL CHECK (suggest_viewed IN (0, 1)),
        PRIMARY KEY (filter_id, order_id)
    );
    CREATE TABLE smart_bucket_files (
        filter_id INTEGER NOT NULL,
        order_id INTEGER NOT NULL,
        position INTEGER NOT NULL CHECK (position >= 0),
        filename TEXT NOT NULL,
        PRIMARY KEY (filter_id, order_id, position),
        FOREIGN KEY (filter_id, order_id) REFERENCES smart_buckets (filter_id, order_id)
            ON DELETE CASCADE
    );
",
    r"
    CREATE TABLE smart_review_items (
        filter_id INTEGER NOT NULL,
        order_id INTEGER NOT NULL,
        position INTEGER NOT NULL CHECK (position >= 0),
        label TEXT NOT NULL,
        description TEXT NOT NULL,
        PRIMARY KEY (filter_id, order_id, position),
        FOREIGN KEY (filter_id, order_id) REFERENCES smart_buckets (filter_id, order_id) ON DELETE CASCADE
    );
    CREATE TABLE smart_review_item_files (
        filter_id INTEGER NOT NULL,
        order_id INTEGER NOT NULL,
        item_position INTEGER NOT NULL,
        position INTEGER NOT NULL CHECK (position >= 0),
        filename TEXT NOT NULL,
        PRIMARY KEY (filter_id, order_id, item_position, position),
        UNIQUE (filter_id, order_id, filename),
        FOREIGN KEY (filter_id, order_id, item_position)
            REFERENCES smart_review_items (filter_id, order_id, position) ON DELETE CASCADE
    );
    -- Existing plans keep their original sequence as single-file stops.
    INSERT INTO smart_review_items SELECT filter_id, order_id, position, filename, '' FROM smart_bucket_files;
    INSERT INTO smart_review_item_files SELECT filter_id, order_id, position, 0, filename FROM smart_bucket_files;
    ALTER TABLE review_layout ADD COLUMN files_mode TEXT NOT NULL DEFAULT 'tree'
        CHECK (files_mode IN ('tree', 'plan'));
",
    r"
    -- One current publication owner per review scope; drafts remain ephemeral.
    CREATE TABLE guided_review_runs (
        pr_id INTEGER,
        repo_owner TEXT,
        repo_name TEXT,
        first_number INTEGER,
        last_number INTEGER,
        run_id TEXT NOT NULL,
        head_sha TEXT NOT NULL,
        base_sha TEXT,
        CHECK ((pr_id IS NOT NULL AND repo_owner IS NULL AND repo_name IS NULL
                    AND first_number IS NULL AND last_number IS NULL)
            OR (pr_id IS NULL AND repo_owner IS NOT NULL AND repo_name IS NOT NULL
                    AND first_number IS NOT NULL AND last_number IS NOT NULL))
    );
    CREATE UNIQUE INDEX guided_review_runs_by_pr ON guided_review_runs (pr_id) WHERE pr_id IS NOT NULL;
    CREATE UNIQUE INDEX guided_review_runs_by_range
        ON guided_review_runs (repo_owner, repo_name, first_number, last_number) WHERE pr_id IS NULL;
",
    r"
    -- Published guides own their receipt and typed agent diagnostics.
    CREATE TABLE guided_review_publications (
        filter_id INTEGER PRIMARY KEY REFERENCES smart_filters (id) ON DELETE CASCADE,
        run_id TEXT NOT NULL CHECK (length(run_id) BETWEEN 1 AND 2048),
        snapshot_id TEXT NOT NULL CHECK (length(snapshot_id) BETWEEN 1 AND 2048),
        validation_receipt TEXT NOT NULL UNIQUE CHECK (length(validation_receipt) BETWEEN 1 AND 2048),
        cost_usd REAL CHECK (cost_usd IS NULL OR cost_usd >= 0),
        session_id TEXT CHECK (session_id IS NULL OR length(session_id) <= 512),
        model TEXT CHECK (model IS NULL OR length(model) <= 512),
        duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0)
    );
    CREATE TABLE guided_review_tool_audit (
        filter_id INTEGER NOT NULL REFERENCES guided_review_publications (filter_id) ON DELETE CASCADE,
        position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 511),
        tool_name TEXT NOT NULL CHECK (length(tool_name) BETWEEN 1 AND 128),
        status TEXT NOT NULL CHECK (status IN ('accepted', 'rejected', 'valid', 'ready')),
        revision INTEGER NOT NULL CHECK (revision >= 0),
        PRIMARY KEY (filter_id, position)
    );
    CREATE TABLE guided_review_tool_issues (
        filter_id INTEGER NOT NULL,
        event_position INTEGER NOT NULL,
        position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 63),
        issue_code TEXT NOT NULL CHECK (length(issue_code) BETWEEN 1 AND 128),
        PRIMARY KEY (filter_id, event_position, position),
        FOREIGN KEY (filter_id, event_position)
            REFERENCES guided_review_tool_audit (filter_id, position) ON DELETE CASCADE
    );
",
    r"
    -- Brief authoring reserves an immutable snapshot before launching its agent.
    CREATE TABLE brief_runs (
        pr_id INTEGER,
        repo_owner TEXT,
        repo_name TEXT,
        first_number INTEGER,
        last_number INTEGER,
        run_id TEXT NOT NULL,
        snapshot_id TEXT NOT NULL,
        head_sha TEXT,
        base_sha TEXT,
        CHECK ((pr_id IS NOT NULL AND repo_owner IS NULL AND repo_name IS NULL
                    AND first_number IS NULL AND last_number IS NULL)
            OR (pr_id IS NULL AND repo_owner IS NOT NULL AND repo_name IS NOT NULL
                    AND first_number IS NOT NULL AND last_number IS NOT NULL))
    );
    CREATE UNIQUE INDEX brief_runs_by_pr ON brief_runs (pr_id) WHERE pr_id IS NOT NULL;
    CREATE UNIQUE INDEX brief_runs_by_range
        ON brief_runs (repo_owner, repo_name, first_number, last_number) WHERE pr_id IS NULL;
    CREATE TABLE brief_publications (
        brief_id INTEGER PRIMARY KEY REFERENCES briefs (id) ON DELETE CASCADE,
        run_id TEXT NOT NULL CHECK (length(run_id) BETWEEN 1 AND 2048),
        snapshot_id TEXT NOT NULL CHECK (length(snapshot_id) BETWEEN 1 AND 2048),
        validation_receipt TEXT NOT NULL UNIQUE CHECK (length(validation_receipt) BETWEEN 1 AND 2048),
        cost_usd REAL CHECK (cost_usd IS NULL OR cost_usd >= 0),
        session_id TEXT CHECK (session_id IS NULL OR length(session_id) <= 512),
        model TEXT CHECK (model IS NULL OR length(model) <= 512),
        duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0)
    );
    CREATE TABLE brief_tool_audit (
        brief_id INTEGER NOT NULL REFERENCES brief_publications (brief_id) ON DELETE CASCADE,
        position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 511),
        tool_name TEXT NOT NULL CHECK (length(tool_name) BETWEEN 1 AND 128),
        status TEXT NOT NULL CHECK (status IN ('accepted', 'rejected', 'valid', 'ready')),
        revision INTEGER NOT NULL CHECK (revision >= 0),
        PRIMARY KEY (brief_id, position)
    );
    CREATE TABLE brief_tool_issues (
        brief_id INTEGER NOT NULL,
        event_position INTEGER NOT NULL,
        position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 63),
        issue_code TEXT NOT NULL CHECK (length(issue_code) BETWEEN 1 AND 128),
        PRIMARY KEY (brief_id, event_position, position),
        FOREIGN KEY (brief_id, event_position)
            REFERENCES brief_tool_audit (brief_id, position) ON DELETE CASCADE
    );
",
    // Retain the comparison base independently of the opaque MCP snapshot identity.
    "ALTER TABLE brief_publications ADD COLUMN base_sha TEXT;",
    "ALTER TABLE review_notes ADD COLUMN head_sha TEXT;
     ALTER TABLE review_notes ADD COLUMN base_sha TEXT;
     ALTER TABLE review_notes ADD COLUMN excerpt TEXT;
     CREATE TEMP TABLE legacy_members AS SELECT f.* FROM smart_bucket_files f
       WHERE NOT EXISTS (SELECT 1 FROM smart_review_items i WHERE i.filter_id=f.filter_id AND i.order_id=f.order_id);
     INSERT INTO smart_review_items SELECT filter_id,order_id,position,filename,'' FROM legacy_members;
     INSERT INTO smart_review_item_files SELECT filter_id,order_id,position,0,filename FROM legacy_members;
     DROP TABLE legacy_members;
     DROP TABLE smart_bucket_files;
     DELETE FROM pr_file_sets;
     DELETE FROM compare_file_sets;",
    // Older search results mixed team and personal requests. Refresh their membership from GitHub.
    "DELETE FROM pr_lists WHERE list_key = 'review_requested';",
    // Preserve existing diff preferences and start double-click commenting off.
    "ALTER TABLE diff_view_settings ADD COLUMN double_click_to_comment INTEGER NOT NULL
        DEFAULT 0 CHECK (double_click_to_comment IN (0, 1));",
    r"
    ALTER TABLE pull_requests ADD COLUMN head_repository TEXT;
    ALTER TABLE pull_requests ADD COLUMN default_branch TEXT;
    ALTER TABLE pull_requests ADD COLUMN head_oid TEXT;
    ALTER TABLE pull_requests ADD COLUMN base_oid TEXT;
    ALTER TABLE pr_stack_layers ADD COLUMN head_repository TEXT;
    UPDATE pr_stacks SET etag = NULL;

    ALTER TABLE folded_stacks RENAME TO old_folded_stacks;
    CREATE TABLE folded_stacks (
        repo_owner TEXT NOT NULL, repo_name TEXT NOT NULL,
        stack_number INTEGER NOT NULL CHECK (stack_number > 0),
        branch_root INTEGER NOT NULL CHECK (branch_root IN (0, 1)),
        PRIMARY KEY (repo_owner, repo_name, stack_number, branch_root)
    );
    INSERT INTO folded_stacks SELECT repo_owner, repo_name, stack_number, 0 FROM old_folded_stacks;
    DROP TABLE old_folded_stacks;
    ",
    // Earlier fetches via the files API could drop patches once GitHub hit its
    // per-PR patch budget. Drop cached file sets containing any patchless file
    // so they reload cleanly on next open.
    "DELETE FROM pr_file_sets WHERE pr_id IN (SELECT pr_id FROM pr_files WHERE patch IS NULL);",
    // Persist the Deleted kind filter toggle alongside the other hidden kinds.
    "ALTER TABLE review_layout ADD COLUMN hide_deleted INTEGER NOT NULL DEFAULT 0
        CHECK (hide_deleted IN (0, 1));",
    r"
    -- Preferences of talking to GitHub (one row): viewed marks are also sent to GitHub, on by default.
    CREATE TABLE github_settings (
        id                    INTEGER PRIMARY KEY CHECK (id = 1),
        mark_viewed_on_github INTEGER NOT NULL DEFAULT 1 CHECK (mark_viewed_on_github IN (0, 1))
    );
",
    // Preserve existing diff preferences and start showing large diffs.
    "ALTER TABLE diff_view_settings ADD COLUMN large_diffs TEXT NOT NULL
        DEFAULT 'shown' CHECK (large_diffs IN ('shown', 'collapsed'));",
    // A pull request's state. Rows cached so far read as open: the lists held only open
    // ones, but a stack layer kept on its own (`put_pull_request`) may have been merged
    // or closed and reads as open until it is fetched again.
    "ALTER TABLE pull_requests ADD COLUMN state TEXT NOT NULL
        DEFAULT 'open' CHECK (state IN ('open', 'closed', 'merged'));",
    // The model the prompt filter runs with, kept like the other view choices; Sonnet to start.
    "ALTER TABLE review_layout ADD COLUMN prompt_filter_model TEXT NOT NULL
        DEFAULT 'sonnet' CHECK (prompt_filter_model IN ('haiku', 'sonnet', 'opus', 'fable'));",
    r"
    -- The pull requests pinned to the queue's Pinned tab, in pin order: user
    -- data, never expired and kept when the cache is cleared, so no foreign key
    -- to the cached rows (a pin whose row is gone is read again by repository
    -- and number).
    CREATE TABLE pinned_pull_requests (
        pr_id       INTEGER PRIMARY KEY,
        repo_owner  TEXT    NOT NULL,
        repo_name   TEXT    NOT NULL,
        number      INTEGER NOT NULL CHECK (number > 0),
        position    INTEGER NOT NULL CHECK (position >= 0)
    );

    -- The queue's tab gains Pinned: the column is re-made with the wider CHECK, its value kept.
    CREATE TEMP TABLE saved_queue_tab AS SELECT id, queue_tab FROM review_queue_view;
    ALTER TABLE review_queue_view DROP COLUMN queue_tab;
    ALTER TABLE review_queue_view ADD COLUMN queue_tab TEXT NOT NULL DEFAULT 'authored'
        CHECK (queue_tab IN ('authored', 'review_requested', 'others', 'pinned'));
    UPDATE review_queue_view SET queue_tab =
        (SELECT queue_tab FROM saved_queue_tab WHERE saved_queue_tab.id = review_queue_view.id);
    DROP TABLE saved_queue_tab;
",
    r"
    -- Diff size summary per pull request, populated alongside branches and review from GraphQL.
    ALTER TABLE pull_requests ADD COLUMN additions INTEGER CHECK (additions IS NULL OR additions >= 0);
    ALTER TABLE pull_requests ADD COLUMN deletions INTEGER CHECK (deletions IS NULL OR deletions >= 0);
    ALTER TABLE pull_requests ADD COLUMN changed_files INTEGER CHECK (changed_files IS NULL OR changed_files >= 0);
",
];

/// Applies every migration newer than the database's `user_version`, each in
/// its own transaction, so a failed migration leaves the previous version
/// intact. A database a newer app migrated past this one's schema is
/// refused, not opened: this app's queries may no longer fit it, and the
/// newer app can still use it.
pub(crate) fn apply_schema_migrations(connection: &mut Connection) -> Result<()> {
    // Read where this database stands; a fresh file is at version 0.
    let current_version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let applied_count = usize::try_from(current_version).context("negative schema version")?;
    if applied_count > SCHEMA_MIGRATIONS.len() {
        bail!(
            "the database was written by a newer version of Quarterdeck (schema {applied_count}, this version knows {}); install the newest version",
            SCHEMA_MIGRATIONS.len()
        );
    }

    // Apply the rest in order, bumping the version inside the same transaction.
    for (index, sql) in SCHEMA_MIGRATIONS.iter().enumerate().skip(applied_count) {
        let next_version = i64::try_from(index + 1)?;
        let transaction = connection.transaction()?;
        transaction
            .execute_batch(sql)
            .with_context(|| format!("schema migration {next_version}"))?;
        transaction.pragma_update(None, "user_version", next_version)?;
        transaction.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upgrading preserves the chosen theme and enables folder colors by default.
    #[test]
    fn folder_heatmap_migration_preserves_appearance() {
        // Set up the schema before the folder heatmap preference existed.
        let mut connection = Connection::open_in_memory().unwrap();
        let before_heatmap = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("ADD COLUMN folder_heatmap"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before_heatmap] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before_heatmap).unwrap())
            .unwrap();
        connection
            .execute(
                "INSERT INTO appearance_settings (id, color_theme) VALUES (1, 'vellum')",
                [],
            )
            .unwrap();

        // Apply the upgrade and inspect both preferences on the same row.
        apply_schema_migrations(&mut connection).unwrap();
        let appearance: (String, bool) = connection
            .query_row(
                "SELECT color_theme, folder_heatmap FROM appearance_settings",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(appearance, ("vellum".into(), true));
    }

    /// Upgrading keeps the other settings and starts sending viewed marks to GitHub.
    #[test]
    fn github_settings_migration_defaults_to_marking_viewed_on_github() {
        // Set up the schema before the GitHub settings existed, with a saved TTL.
        let mut connection = Connection::open_in_memory().unwrap();
        let before = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("CREATE TABLE github_settings"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before).unwrap())
            .unwrap();
        connection
            .execute(
                "INSERT INTO cache_settings (id, ttl_hours) VALUES (1, 72)",
                [],
            )
            .unwrap();

        // Apply the upgrade: the TTL stays, and a new row defaults to on.
        apply_schema_migrations(&mut connection).unwrap();
        let ttl_hours: u32 = connection
            .query_row("SELECT ttl_hours FROM cache_settings", [], |row| row.get(0))
            .unwrap();
        assert_eq!(ttl_hours, 72);
        connection
            .execute("INSERT INTO github_settings (id) VALUES (1)", [])
            .unwrap();
        let enabled: bool = connection
            .query_row(
                "SELECT mark_viewed_on_github FROM github_settings",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(enabled);
    }

    /// Upgrading a saved plan preserves its file sequence and starts each file as one stop.
    #[test]
    fn walkthrough_migration_preserves_legacy_plan_membership() {
        let mut connection = Connection::open_in_memory().unwrap();
        let before = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("CREATE TABLE smart_review_items"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before).unwrap())
            .unwrap();
        connection
            .execute_batch(
                "INSERT INTO smart_filters (id,pr_id,head_sha,generated_at) VALUES (1,9,'head',10);
            INSERT INTO smart_buckets VALUES (1,2,'Core','Read this first',0);
            INSERT INTO smart_bucket_files VALUES (1,2,0,'b.rs'), (1,2,1,'a.rs');",
            )
            .unwrap();
        apply_schema_migrations(&mut connection).unwrap();
        let mut statement = connection.prepare("SELECT filename FROM smart_review_item_files WHERE filter_id=1 ORDER BY item_position,position").unwrap();
        let members: Vec<String> = statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(members, ["b.rs", "a.rs"]);
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM smart_review_items", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            2
        );
    }

    /// Widening the queue tab's CHECK for Others keeps the saved tab.
    #[test]
    fn keeps_the_saved_tab_when_others_is_added() {
        // Set up: a database at the version before Others, showing the Review tab.
        let mut connection = Connection::open_in_memory().unwrap();
        let before_others = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("'others'") && sql.contains("review_queue_view"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before_others] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before_others).unwrap())
            .unwrap();
        connection
            .execute(
                "INSERT INTO review_queue_view (id, detail_scroll_row, detail_scroll_row_offset, queue_tab)
                 VALUES (1, 0, 0, 'review_requested')",
                [],
            )
            .unwrap();

        // Act and expect: the tab survives, and Others is now allowed.
        apply_schema_migrations(&mut connection).unwrap();
        let tab: String = connection
            .query_row("SELECT queue_tab FROM review_queue_view", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(tab, "review_requested");
        connection
            .execute("UPDATE review_queue_view SET queue_tab = 'others'", [])
            .unwrap();
    }

    /// Widening the queue tab's CHECK for Pinned keeps the saved tab, and
    /// the pins table starts empty.
    #[test]
    fn keeps_the_saved_tab_when_pinned_is_added() {
        // Set up: a database at the version before Pinned, showing the Others tab.
        let mut connection = Connection::open_in_memory().unwrap();
        let before_pinned = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("'pinned'") && sql.contains("review_queue_view"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before_pinned] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before_pinned).unwrap())
            .unwrap();
        connection
            .execute(
                "INSERT INTO review_queue_view (id, detail_scroll_row, detail_scroll_row_offset, queue_tab)
                 VALUES (1, 0, 0, 'others')",
                [],
            )
            .unwrap();

        // Act and expect: the tab survives, Pinned is now allowed, no pins yet.
        apply_schema_migrations(&mut connection).unwrap();
        let tab: String = connection
            .query_row("SELECT queue_tab FROM review_queue_view", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(tab, "others");
        connection
            .execute("UPDATE review_queue_view SET queue_tab = 'pinned'", [])
            .unwrap();
        let pins: i64 = connection
            .query_row("SELECT COUNT(*) FROM pinned_pull_requests", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(pins, 0);
    }

    /// A database migrated by a newer app is refused, and left as it is.
    #[test]
    fn refuses_a_newer_schema() {
        // Set up: a database one migration ahead of this app.
        let mut connection = Connection::open_in_memory().unwrap();
        let newer = i64::try_from(SCHEMA_MIGRATIONS.len() + 1).unwrap();
        connection
            .pragma_update(None, "user_version", newer)
            .unwrap();

        // Act and expect: refused, the version untouched.
        let error = apply_schema_migrations(&mut connection).unwrap_err();
        assert!(error.to_string().contains("newer version of Quarterdeck"));
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, newer);
    }

    /// Dropping patchless file sets clears truncated caches while keeping complete ones.
    #[test]
    fn patchless_file_set_migration_drops_only_sets_with_missing_patches() {
        // Set up: a database right before the cleanup migration with one complete
        // file set and one file set containing a patchless entry.
        let mut connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch("PRAGMA foreign_keys = ON;")
            .unwrap();
        let before_cleanup = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("WHERE patch IS NULL"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before_cleanup] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before_cleanup).unwrap())
            .unwrap();
        connection
            .execute_batch(
                "INSERT INTO pull_requests (
                    id, repo_owner, repo_name, number, title, author_login,
                    author_avatar_url, html_url, draft, created_at, updated_at, fetched_at
                 ) VALUES
                    (1, 'o', 'r', 1, 'complete', 'a', '', 'https://example.com/1', 0, 't1', 't1', 1),
                    (2, 'o', 'r', 2, 'truncated', 'a', '', 'https://example.com/2', 0, 't1', 't1', 1);
                 INSERT INTO pr_file_sets (pr_id, updated_at, head_sha, base_sha, last_used_at)
                 VALUES
                    (1, 't1', 'h1', 'b1', 1),
                    (2, 't1', 'h2', 'b2', 1);
                 INSERT INTO pr_files (pr_id, position, filename, status, additions, deletions, patch)
                 VALUES
                    (1, 0, 'a.rs', 'modified', 1, 0, '@@ -1 +1 @@\n+x'),
                    (2, 0, 'a.rs', 'modified', 1, 0, '@@ -1 +1 @@\n+x'),
                    (2, 1, 'b.rs', 'modified', 0, 0, NULL);",
            )
            .unwrap();

        // Act and expect: only the set with a patchless file is removed (and its rows cascade).
        apply_schema_migrations(&mut connection).unwrap();
        let remaining_sets: Vec<i64> = connection
            .prepare("SELECT pr_id FROM pr_file_sets ORDER BY pr_id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let remaining_files: Vec<i64> = connection
            .prepare("SELECT pr_id FROM pr_files ORDER BY pr_id, position")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(remaining_sets, [1]);
        assert_eq!(remaining_files, [1]);
    }

    /// Upgrading preserves an existing review layout row and starts `hide_deleted` off.
    #[test]
    fn hide_deleted_migration_preserves_review_layout() {
        let mut connection = Connection::open_in_memory().unwrap();
        let before_deleted = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("ADD COLUMN hide_deleted"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before_deleted] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before_deleted).unwrap())
            .unwrap();
        connection
            .execute(
                "INSERT INTO review_layout (
                    id, file_tree_visible, stack_review, hide_viewed,
                    hide_code, hide_tests, hide_generated, hide_unchanged_moves,
                    comment_destination, files_mode
                 ) VALUES (1, 1, 'layer', 0, 0, 1, 0, 1, 'github', 'tree')",
                [],
            )
            .unwrap();

        apply_schema_migrations(&mut connection).unwrap();
        let flags: (bool, bool, bool) = connection
            .query_row(
                "SELECT hide_tests, hide_unchanged_moves, hide_deleted FROM review_layout",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(flags, (true, true, false));
    }

    /// Upgrading keeps the saved diff preferences and starts showing large
    /// diffs; the column takes only the values `LargeDiffs` stores.
    #[test]
    fn large_diffs_migration_preserves_diff_settings() {
        // Set up the schema before the large diff preference, with saved diff settings.
        let mut connection = Connection::open_in_memory().unwrap();
        let before = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("ADD COLUMN large_diffs"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before).unwrap())
            .unwrap();
        connection
            .execute(
                "INSERT INTO diff_view_settings
                    (id, layout, highlight, whitespace, wrapping, double_click_to_comment)
                 VALUES (1, 'split', 'words', 'ignore', 'wrap', 1)",
                [],
            )
            .unwrap();

        // Apply the upgrade: the saved row stays, and large diffs show.
        apply_schema_migrations(&mut connection).unwrap();
        let saved: (String, bool, String) = connection
            .query_row(
                "SELECT layout, double_click_to_comment, large_diffs FROM diff_view_settings",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(saved, ("split".into(), true, "shown".into()));

        // The CHECK takes the collapsed value and refuses any other.
        connection
            .execute(
                "UPDATE diff_view_settings SET large_diffs = 'collapsed'",
                [],
            )
            .unwrap();
        assert!(
            connection
                .execute("UPDATE diff_view_settings SET large_diffs = 'hidden'", [])
                .is_err()
        );
    }

    /// Upgrading keeps the cached pull requests as open ones; the state
    /// column takes only the values `PullRequestState` stores.
    #[test]
    fn pull_request_state_migration_keeps_pull_requests_open() {
        // Set up the schema before the state column, with one cached pull request.
        let mut connection = Connection::open_in_memory().unwrap();
        let before = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("ADD COLUMN state"))
            .unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before).unwrap())
            .unwrap();
        connection
            .execute(
                "INSERT INTO pull_requests (
                    id, repo_owner, repo_name, number, title, author_login,
                    author_avatar_url, html_url, draft, created_at, updated_at, fetched_at
                 ) VALUES (1, 'octo', 'widgets', 1, 'Gadgets', 'octo', '', '', 0, 't1', 't1', 1)",
                [],
            )
            .unwrap();

        // Apply the upgrade: the row stays, open.
        apply_schema_migrations(&mut connection).unwrap();
        let state: String = connection
            .query_row("SELECT state FROM pull_requests", [], |row| row.get(0))
            .unwrap();
        assert_eq!(state, "open");

        // The CHECK takes merged and closed, and refuses any other value.
        for state in ["merged", "closed"] {
            connection
                .execute("UPDATE pull_requests SET state = ?1", [state])
                .unwrap();
        }
        assert!(
            connection
                .execute("UPDATE pull_requests SET state = 'draft'", [])
                .is_err()
        );
    }

    /// Upgrading keeps the saved review layout and starts the prompt filter
    /// on Sonnet; a picked model reads back, and the column refuses others.
    #[test]
    fn prompt_filter_model_migration_preserves_review_layout() {
        // Set up the schema before the prompt filter model, with a saved layout, in a file.
        let before = SCHEMA_MIGRATIONS
            .iter()
            .position(|sql| sql.contains("ADD COLUMN prompt_filter_model"))
            .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("layout.sqlite");
        let mut connection = Connection::open(&path).unwrap();
        for sql in &SCHEMA_MIGRATIONS[..before] {
            connection.execute_batch(sql).unwrap();
        }
        connection
            .pragma_update(None, "user_version", i64::try_from(before).unwrap())
            .unwrap();
        connection
            .execute(
                "INSERT INTO review_layout (
                    id, file_tree_visible, stack_review, hide_viewed,
                    hide_code, hide_tests, hide_generated, hide_unchanged_moves,
                    hide_deleted, comment_destination, files_mode
                 ) VALUES (1, 0, 'combined', 1, 0, 1, 0, 0, 1, 'local', 'plan')",
                [],
            )
            .unwrap();

        // Apply the upgrade: the new column starts at Sonnet and takes only known models.
        apply_schema_migrations(&mut connection).unwrap();
        let model: String = connection
            .query_row("SELECT prompt_filter_model FROM review_layout", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(model, "sonnet");
        assert!(
            connection
                .execute("UPDATE review_layout SET prompt_filter_model = 'gpt'", [])
                .is_err()
        );
        drop(connection);

        // Expect the old row to read as before, with Sonnet, and a pick to round-trip.
        let store = crate::UiStateStore::open(&path).unwrap();
        let layout = store.review_layout().unwrap().unwrap();
        assert_eq!(layout.prompt_filter_model, qd_studio::ClaudeModel::Sonnet);
        assert_eq!(layout.stack_review, crate::StackReviewMode::Combined);
        assert_eq!(layout.files_mode, crate::FilesMode::Plan);
        assert!(layout.hide_viewed);
        let picked = crate::ReviewLayoutState {
            prompt_filter_model: qd_studio::ClaudeModel::Haiku,
            ..layout
        };
        store.put_review_layout(&picked).unwrap();
        assert_eq!(store.review_layout().unwrap(), Some(picked));
    }
}
