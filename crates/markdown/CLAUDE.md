# qd-markdown

| Module | Holds |
|---|---|
| `markdown_document` | `MarkdownDocument::parse`, the entry point |
| `document_builder` | pulldown-cmark events → blocks (container stack + one open inline text) |
| `markdown_block` | `MarkdownBlock` enum |
| `single_newline` | `SingleNewline` (LineBreak / Space): what a soft line break in a paragraph becomes, chosen by each `MarkdownDocument::parse` caller |
| `rich_document` | styled draft projection and source offsets for editing |
| `rich_blocks` | parsed block delimiters and list item spans |
| `block_containers` | quotes and list items from the parser's events; `lazy_lines`: rows inside them lacking a marker or the indentation they ask for (lazy continuations), in `RichBlocks::lazy_line`, found in one walk over the rows with a stack of the open containers; a text holding a `|` is scanned again with GitHub's tables on (`scan`), so a row after a quoted table is outside the quote as in the Preview, while the rich projection still parses without tables |
| `github_parser_options` | `GITHUB_PARSER_OPTIONS` (tables, strikethrough, task lists): the Preview's parse and the container scan |
| `lazy_line` | `LazyLine`: a lazy continuation row, how far the markers it carries reach, and the `opening` (its innermost block's first row up to the content) |
| `row_lead` | `RowLead`: what Rich text shows before a lazy line without markers: the displayed range of its `opening` (`RichDocument::row_leads`, display offsets) |
| `container_continuation` | quote markers and indentation for subsequent lines in a nested block |
| `block_format` | editable block prefix kinds |
| `inline_mark` | original inline delimiters and link destinations |
| `fence_delimiters` | matching delimiters around edited literal code |
| `markdown_fence` | source ranges of fenced code and top-level suggestions |
| `inline_text` / `inline_style` / `styled_run` / `link_range` | flattened inline text: one string, sorted non-overlapping styled runs, link ranges |
| `heading_level`, `markdown_list`, `list_item`, `task_state`, `markdown_table`, `column_alignment` | block payload types |
| `html_text` | raw HTML → readable text (`strip_html`, `<br>` detection) |
| `bare_urls` | bare `http(s)://` URLs → link ranges (GitHub autolink literals) |

- UI-free: no gpui. The app's `markdown_view` renders the document.
- Supported: CommonMark + tables, strikethrough, task lists, bare URL autolinks. Raw HTML keeps only its text; images become links labeled with alt text.
- Not supported (yet): `#123` / `owner/repo#123` references and `@mentions` (need repo context), syntax highlighting, footnote definitions (flow in as paragraphs), `> [!NOTE]` alerts.
- Single newlines: GitHub renders issues, pull requests (descriptions, comments, review comments) and discussions with each single newline as a line break, Markdown files joined with a space (GitHub Docs, "Basic writing and formatting syntax" → Line breaks). `SingleNewline::LineBreak` pushes `\n` into the inline text (as a hard break does), `Space` a space.
- Runs are byte ranges on char boundaries, sorted and non-overlapping: gpui's `StyledText` requires that.
- Public-API tests live in `tests/parse_markdown.rs`; helper unit tests sit beside their code.
