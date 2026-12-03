# qd-markdown source

Parses the Markdown GitHub uses (pull request descriptions, comments) into a small typed document: blocks such as paragraphs, lists and tables, each holding its text already flattened into one string with styled ranges and links. It does not render anything and does not know gpui; the app's `markdown_view` turns the document into elements. Raw HTML is not rendered: only its readable text is kept.

The editable projection retains original source offsets for styled text, inline delimiters, list items and code fences. The comment editor uses these offsets to apply changes and select the exact replacement code of a GitHub suggestion. Edits inside a fenced code block continue its quote or list prefix on each new line. In prose, the comment editor writes the markers for Return itself; pasted lines are inserted as written.
