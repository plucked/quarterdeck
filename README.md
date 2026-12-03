# Quarterdeck

A fast native macOS app for reviewing GitHub pull requests: the ones you opened and the ones waiting for your review, including GitHub's stacked pull requests. Written in Rust on [gpui](https://www.gpui.rs).

## Features

**Starting up**
- A short intro movie plays while Quarterdeck loads your queue and syncs with GitHub, then fades into the app. Click it to skip, or launch with `--no-splash` to open immediately without the movie or fade. Its bottom right corner shows the version.
- A small dot beside the app name shows when Quarterdeck is loading a pull request or coloring syntax. Hover over it to see the current step.
- Your previous selection is restored when available. Otherwise, startup opens **Mine** and selects its first stack, or its first standalone pull request when there are no stacks.

**Your review queue**
- Four lists: **Mine** (pull requests you opened), **To review** (open PRs with a pending request for you personally, including repeat requests), **Others** (everyone else's open pull requests in repositories you choose) and **Pinned** (the ones you pinned), with counts.
- Pin the pull requests you are working on to keep them in one place: hover any row (in any tab, the Opened group or a stack) and click its pin, or select one and press P. The **Pinned** tab (⌘4) lists them in the order you pinned them, merged and closed ones too, until you unpin them (the pin again, or P; one no other list shows then goes back to the Opened group). Since that list has no repository headers, each row names its repository before the number (`widgets#12`, or `octo/widgets#12` when two repositories of that name show). Up to 20 at a time; at 20, unpin one first. Pins are kept across launches and survive Settings → GitHub → Clear cache; each refresh brings them up to date (one request per pinned pull request no other list holds, none for merged ones). A pinned pull request GitHub no longer finds (its repository deleted, or your access gone) says **Not found** on its row and is left alone until you refresh with ⌘R or pin it again. With a combined stack review open, P pins the selected layer.
- PRs are grouped by repository and stack. GitHub stacks and PRs linked by matching base and head branches share the same queue rows. A single chain reads straight down from base to tip. When a parent has multiple children, the rail forks and siblings align at the same depth. **To review** shows the whole stack when any layer needs your review. Other layers are dimmed and can still be opened. Only pending requests count toward the tab total. Groups fold, and stay folded across launches.
- Each row shows whether it is a draft, its number, author, how long ago it changed, the branch it goes into and the one it comes from (`main ← feat/login`), and how you last reviewed it: a green check (approved), a red cross (changes requested), a ring with … (commented) or a dash (your review was dismissed); hover it for the words. A pending request on a PR you previously reviewed is labeled **Review again**. Requested stack layers carry a **Review** or **Review again** badge.
- Search the queue from the field under the tabs (⌘K): type words of a title, author, branch or repository, or a number (`#123` or `123`). Every word has to match. All four tabs narrow at once, and their counts show where the matches are. When one layer of a stack matches, the whole stack stays in view with the other layers dimmed. Escape clears the search (press it again to leave the field), and Return opens the first match. Searching never changes what is open on the right, and opens folded groups for as long as you search.
- Open any pull request by number or link, merged and closed ones too: type `owner/name#123`, paste its GitHub link (`…/pull/123/files` and comment links work too), or type a number to get an **Open owner/name#123** row for each repository you know. Links pasted from chat with brackets, quotes or a trailing full stop work too. If your queue already shows that pull request, the search just finds it, and Return opens exactly that one (not a longer number that also matches); when it is in another tab, a **Show owner/name#123 in To review** row says so at the top, and Return goes there. After Return, the keys go back to the review, so `]`, `v` and the like work at once. Opened pull requests stay in an **Opened** group at the top of every tab (the 20 most recent, kept across launches), each row naming its repository like the Pinned tab's. Merged and closed ones are marked as such, and a pull request you merge or close in Quarterdeck keeps saying so even while GitHub's search still lists it as open. Remove one with its ×. When one of them shows up in a tab after a refresh, it moves there; one you reviewed stays in Opened, as no tab lists it. Quarterdeck has no list of recently merged pull requests, because keeping one current would cost GitHub search requests on every refresh. Open the ones you need by number.
- Refreshes on its own (at launch, every 5 minutes, and when you come back to the window after a while) or with ⌘R. Each refresh also checks whether the open pull request got new commits (free when nothing changed), whether you opened it from a list, a stack or just merged it, and reloads its files when it did. An unchanged review keeps your scroll position, file search and folded files.

**Following other people's work**
- Choose repositories in Settings → Repositories (type `owner/name` or paste a GitHub link, or pick one your queue already has), and the Others tab lists their open pull requests that you did not open.
- Each repository has its own filter, opened from the button on its header: hide drafts, hide the ones already asking for your review, only those updated in the last 7 or 30 days, and labels (with their GitHub colors) and authors (with their avatars) as chips (click to show only those, ⌥-click to hide), with counts that say what each chip would show; chips that would show nothing are left out. Filters are kept, and the header shows `4 / 12` while one narrows the list.
- Hide pull requests by branch in Mine, To review and Others at once (pinned ones stay) (Settings → Filters): add a pattern such as `feat/legacy-*` (`*` matches anything, `?` one character) and pick whether it looks at the branch a pull request comes from, the one it goes into, or either.

**Stacked pull requests**
- Review one layer or combine the path from the lowest unmerged ancestor through the selected PR. Sibling branches stay outside that diff. At a fork, choose the next child in the sidebar.
- In **Diff** and **Guided review**, the selected tab extends to show **Layer / Combined**. Summary and Brief tuck those options away. Choose individual layers in the sidebar.
- Step through layers with `{` and `}`, switch between layer and combined with `c`, and ⇧-click a layer in the sidebar to start the combined range there.

**Reading diffs**
- The middle pane has **Summary**, **Diff**, **Guided review** and **Brief** tabs in the pull request header. Click the PR title to open it on GitHub. Hover over the title to see it in full with the author's avatar and username. The title and head branch use the space beside the tabs and end in an ellipsis when they run out of room. Hovering either one fades the tabs out while the text expands. The branch preview also reveals the base branch. Summary shows the pull request's description, while Diff remains the default.
- **Focus Mode** (⇧⌘F or the framing icon on the right of the top bar) gives the current view the full width of the window. The PR header and side panels return when you leave Focus Mode.
- The side pane uses the same rounded tabs for **Files**, **Review**, **Actions** and **Checks**. Its bubble expands to show **GitHub / Local** in Review or **Merge / Close** in Actions, with motion that respects Reduce Motion.
- Eight color themes made for reading code, four light and four dark (Settings → Appearance, with a live preview; Graphite by default): every color readable against its background, and diffs in blue (added) and orange (removed), which stay distinct with red-green colour blindness. Interface in Schibsted Grotesk, code in JetBrains Mono (both built in).
- Show the unchanged code above, below and between the changes: 20 lines at a time or all of it, from the bar over each gap. The file is fetched once, on the first click, and kept.
- Unified or side-by-side diffs, syntax highlighting, changed words highlighted inside lines, wrapping or sideways scrolling, and whitespace changes folded away (all in Settings).
- A file tree beside the diff with an icon for each file's type (languages, configs, Docker and Git files, Unity assets and more), added and removed lines per file and folder, each folder's changed-file count including its subfolders, and a badge for added, removed and moved files. Fold folders one by one, or all at once with Collapse all / Expand all. The tree icon in a file's diff header jumps to that file in the tree.
- Optional folder heatmap (Settings → Appearance, on by default): folder names and counts go from cold blue to warm orange as more files change, using colors matched to each theme. Counts include moves and binary changes that match the current filters. Hide viewed removes reviewed files from folder counts, line totals and heat; collapsing folders keeps their matching descendants counted.
- Filters by kind (code, tests, generated, moved) and by file type, with live counts, and a switch to hide viewed files.
- **Focus Drawer**: the **Diff** tab uses the file tree; the separate **Guided review** tab uses an ordered Guide navigator. Search paths with fuzzy matching or choose **Contents** to search complete text at the loaded revision, including unchanged lines; click a matching line to read its surrounding source. Coverage counts searched text files, unavailable files (including binaries and oversized texts), and failures. Kind and Type filters live behind the filter button; guide navigation lives in Guided review mode. A horizontal viewed control combines the count and progress bar, with Hide viewed, Reset viewed and Undo. A folder’s Viewed checkbox marks or unmarks only files matching the active filters, including matches in collapsed subfolders.
- **Filter with prompt**: the sparkle button beside the filter button opens a drawer where you describe, in your own words, which files you want out of the way, for example "Hide all files that have pure mechanical changes but their logic remains the same". Pick the Claude model (Haiku, Sonnet, Opus or Fable; your pick is remembered) and press **Filter** (or ⌘↩). Local Claude Code reads the diffs of every file you have not marked viewed and lists the files that match, each with a one-line reason; click one to jump to it. Nothing changes until you press **Mark N viewed**, which marks the listed files viewed in one step (so Hide viewed tucks them away, and Undo brings them back); Either button ends the filter: the list and your instruction are cleared and the drawer closes (your model pick stays); **Dismiss** marks nothing. The list is made for the commits you are looking at: a new push clears it, and files that changed or that you viewed meanwhile are left alone. Needs Claude Code installed and logged in; like briefs, the run sends the diffs it reads to Anthropic.
- **Guided reviews**: choose the main **Guided review** tab, then **Create guided review** to have local Claude Code (Opus, high effort) organize the PR or combined stack range into ordered buckets and a suggested reading order for steps and the files inside each group. Single-file and grouped steps share one guided diff workspace with the review note above their files. Files start expanded; marking one viewed collapses its diff. Related assets or mechanical files can form one review item with a normal checkbox, so hundreds of binaries need only one stop. The Diff tab returns to ordinary browsing, and returning to Guided review restores the selected step, folds and scroll. Each bucket can be marked viewed at once. **Mark group viewed** immediately opens the next unfinished item in the guided order, continuing across buckets. Guided reviews survive relaunch and cache cleanup; **Refresh guide** replaces the guide while preserving viewed marks. Outdated guides keep exact saved membership, and new files appear as ungrouped until refreshed. Existing guides retain their saved items and file order; refresh them to apply the new grouping and ordering instructions. Generation shows progress and can be cancelled. Needs Claude Code installed and logged in; like briefs, its read-only run sends the code it reads to Anthropic. Claude now builds the guide through a private per-run MCP connection: overlap or missing-file errors return directly to the agent for repair before anything is saved. The prior guide survives cancellation, validation failures and save errors. If saving fails after generation, **Retry save** saves the completed guide without another Claude run; **Discard** removes that unsaved draft. Unsaved drafts last for this session and are discarded if the reviewed commits change.
- Mark files viewed (`v` marks the current one and jumps to the next); marks are kept, and drop off when a file changes again, as on GitHub: such a file opens unviewed with a **Changed** pill in its header (hover it: changed since you marked it viewed) and a dot on its box in the file tree, until you mark it viewed again. A renamed file without changes that came from a whole-diff download cannot be compared, so it only opens unviewed. **Reset viewed** beside the Files progress label clears every viewed mark in the current PR or combined range, including files hidden by filters, and every **Changed** hint with them.
- Viewed marks also tick (or clear) the file's **Viewed** checkbox on GitHub, about a second after your last change, so a burst of marks or an Undo goes out together. This covers single pull requests and stack layers; combined reviews stay local, since their files belong to no single layer. Turn it off in Settings → GitHub → Viewed files. It only sends: marks you set on GitHub are not read back. If GitHub refuses, a short line under the viewed bar of that pull request says why, and where to switch sending off; it stays while the rest of that burst goes out, and goes once a later mark of that pull request goes through. If GitHub keeps asking to slow down, the waiting marks are dropped; the next one you set is sent again.
- The top file's header stays visible while scrolling its diff, keeping its name, tree button and Viewed checkbox within reach.
- A file path too long for its row keeps the file name whole: the folders give way first, shortened from the start (`…/widgets/gadget.rs`), and hovering the path shows it in full. This holds in diff headers, the content search preview and the Review tab's lists of drafts and local notes. A file moved without a new name shows only its old folder before the new path (`src/old/ → src/new/gadget.rs`).
- Press ⌘F to find text in every file of the diff, including added lines, removed lines, any context you’ve expanded and files that are folded. Search starts where you are reading, and the bar shows the match count and which file the current match is in. Typing never unfolds a file: a match in a folded file is counted and can be the current one, but the diff only scrolls to matches it already shows. Return goes to the next match (into the next file when needed, unfolding a folded file; a viewed file stays viewed), and when the current match is still folded away it first shows that one. Shift-Return goes back, and Escape closes Find. In Guided review it searches the files of the current step; files hidden by filters or Hide viewed are left out.
- Every file shows its diff, large ones included; viewed files start folded. To have files over 400 changed lines start folded to their header instead (one click shows them), choose **Settings → File Diff → Large diffs → Collapse**; the open review follows at once. Files over 20,000 changed lines (a lockfile, vendored or generated code) always start folded, so the review stays quick; one click shows them too.
- Pull requests with more than 500 files try one diff download first, falling back to the paginated files API if GitHub has not prepared the diff yet. Pull requests beyond the API's 3,000-file limit still need a complete diff; an incomplete fallback is never saved as the full review.

**Commenting and reviewing**
- Click the `+` beside any diff line to comment, also on lines you revealed around the changes. In split view, both columns have a gutter button. To comment on several lines, select them on one side where they show together (across revealed lines too) and click **Comment on lines…**, or Shift-click another line’s `+` to extend an open comment. Double-click selects a word by default. To open a comment with a double-click, turn on **Settings → File Diff → Double-click to comment**.
- Reply to, edit, delete and resolve GitHub conversations. A conversation's first line holds its author, date, state and actions. The link icon there copies the conversation's GitHub link, for a colleague or for Claude; it shows a check for a moment once copied.
- GitHub's API takes line comments only on the changed lines and the few lines of context around them (GitHub's website can do more, its API cannot). So a GitHub comment on other lines, ones you revealed or a range that runs past the changes, goes to GitHub as a comment on the file, starting with a link to those lines, which GitHub shows as a snippet of them. The composer says so before you type, and such drafts carry a **File comment** mark. Comments whose lines the diff does not show (a draft on lines you revealed before a relaunch, a comment made on GitHub's website outside the changes) sit under the file's header with **Show in file**, which reveals those lines and moves the comment under them. The link always names the lines in the pull request's latest commit, so a comment on unchanged lines of the old side links the same lines there. Lines of the old side that run past the changes and end on a removed line cannot go to GitHub this way (the latest commit no longer has that line); the composer says so, and you can comment on the removed lines and the rest separately, or keep it as a local note. It needs the full commit to link the lines; until it is known the composer says it cannot be sent. Local notes work on any line.
- To propose a replacement, start a GitHub comment on one or more changed lines of the new version (or their context) and click **Suggest change**; GitHub can apply suggestions only there. Edit the prefilled code and add the draft to your review.
- Each comment goes either to GitHub, as a draft in your next review, or stays local. GitHub comments, replies, edits and review summaries open in **Rich text**. Apply a style as you type or format a selection. Use **Markdown** to edit the source and **Preview** to read the rendered draft. As on GitHub, a single line break in a comment, a note or a pull request description shows as a line break. Formatting buttons stay visible while they fit, with the rest under **More**; quote and list buttons keep the line below out of the block with a blank line. A line written directly under a quote without its `>` belongs to the quote in Markdown; Rich text shows it with the quote's bar. In a rich list, Return starts another item, Return on an empty item ends the list, and Shift-Return continues the current item on a new line. In a quote, Return and Shift-Return start the next line inside the quote, and Return on an empty quoted line leaves the quote (one level at a time), so your answer below it is not pulled into the quote. Bold (⌘B), italic (⌘I), links (⌘K) and undo/redo (⌘Z/⇧⌘Z) also have shortcuts.
- To post one comment without starting a review, as GitHub's **Add single comment** does, click **Comment now** (⇧⌘↩) instead of **Add to review** (⌘↩); in a conversation, **Reply now** beside **Add reply**. It goes to GitHub at once, outside your drafts, which stay as they are. While you have a pending review on GitHub (one started on the web), it is disabled: GitHub refuses a comment outside that review, and a reply would join it, so submit or discard it first. It also waits while your review is being submitted. If GitHub refuses it, the reason shows in the editor, which keeps your text. If the answer is lost (a timeout, a connection error or a server error), GitHub may have received it anyway: the editor warns you to check the conversation before trying again, and **Comment now** waits until Quarterdeck has read the conversations again. If you then add it to your review with ⌘↩ instead, the status line reminds you to check the conversation first. If you closed the editor or moved on meanwhile, the comment is kept as a draft in your next review of that pull request, and the status line says so; when it may have been posted, check the conversation before submitting, so it does not go out twice. Text you change while it posts stays in the editor. On GitHub a single comment is a review that only comments, so, as on GitHub, a pull request that asked for your review may leave **To review** at the next refresh.
- Submit a GitHub review: comment, approve or request changes, with a summary. If it fails partway, the comments GitHub already took wait in your pending review on GitHub: the status line says how many, that **Submit again** sends only the rest into it, and that discarding it deletes them. If an answer is lost (a timeout, a connection error or a server error), GitHub may have taken that part anyway: the status line says to check the conversation on GitHub before submitting again, and **Submit review** waits until Quarterdeck has read the conversations again.
- Local notes copy as Markdown, with the file, the lines and the code around them, ready to paste to an AI agent. **Send to Claude…** in the Review tab also lets you choose an active local Claude Code session by name, working folder, activity and session ID. The session list fills the available panel height, with search and send controls kept visible. Sessions are grouped by repository, with linked worktrees together and a count of matching sessions per heading. Search by name, repository, folder, Git branch, full path or session ID; use the arrow keys to select and Enter to send. Compact folder labels and Git branches keep repositories and worktrees readable, with full details on hover. Repository groups and branches load in the background after the session list appears. The list refreshes when opened, and the destination is rechecked before sending.
- Sent notes include a short explanation that they came from a user reviewing in Quarterdeck and that Quarterdeck cannot receive replies. Notes remain saved here. A submission is not a delivery acknowledgement: check Claude for receipt, questions or an approval prompt; its inbound permissions still apply. Requires an installed CLI supporting `claude agents --json` and a local inbox.

**Briefs written by Claude (experimental)**
- Claude builds pages through a private MCP connection. Invalid anchors or malformed widgets return to Claude for repair before publication. The saved brief stays readable while a replacement is written and remains available if it fails or is cancelled. A completed brief that fails to save offers **Retry save** without another Claude run, or **Discard**. Unsaved briefs are retained for this session while their reviewed commits remain current.
- Switch a pull request from **Diff** to **Brief** and click **Write brief**: Claude Code reads the change's diffs and walks you through it the way a colleague would: why it exists, the context you need, what changes and what stays the same, the order to read it in, how it works, and its limits. It explains; it does not review or judge the change.
- Before writing, say how well you know the area: **I know this code well** gives just the change, **I know the area roughly** explains the mechanisms it touches, and **I'm new to this area** starts with background on that part of the system, read from the surrounding code. Quarterdeck remembers the answer per repository until you quit.
- Briefs are kept: a ✦ in the sidebar marks pull requests that have one, and a brief says above it which commit it was written for, and warns with **Write again** when the pull request has moved on since.
- Something wrong or weird in a brief? **Report…** at the right of the line above it saves your feedback, the brief, and available publication evidence (including the MCP receipt and repair history). Reports made in the session that generated the brief also include the accepted raw artifact and transcript. Reports are written to `~/Library/Application Support/Quarterdeck/brief-reports/`. Hand the folder's `report.md` to a Claude Code session in this repository to improve the brief tool. Code in the brief is quoted from the diff itself, and every quote opens the diff at that line. A larger change reads like a short presentation: pages from the overview through each mechanism to what to check, with tabs to jump and buttons to the next page. Where a picture explains more, the brief draws diagrams: who owns what and where data goes (before and after, when the change reshapes it), state machines, and message sequences.
- Claude gets a shallow checkout of the pull request's head commit (Git LFS files left out), plus its diff, to follow callers, types and tests. It can only read files in that checkout, which is deleted when the brief is done; it cannot run or change anything. The code it reads is sent to Anthropic.
- Needs [Claude Code](https://claude.ai/code) installed and logged in, and `git` (Xcode's command line tools). Saved briefs survive relaunch and cache cleanup.
- **Window → Brief Gallery** shows every part a brief can have on sample text, without running Claude.

**Acting on a pull request**
- From the side panel's Actions tab: merge with any merge method the repository allows, as admin when you may bypass its rules, or through its merge queue. Merging a GitHub stack layer also merges the native layers below it. A branch match is used for reading and navigation only.
- The side panel's Checks tab shows how the CI checks of the shown pull request stand (in a stack, the shown layer's). It uses the latest run of each workflow, so superseded failures and cancellations do not count. It leads with a verdict and an outcome bar, lists what failed, what still runs and which required checks have not reported yet (GitHub's "Expected": the base branch requires them, but nothing has started them), then every check by workflow and called workflow, folded, with skipped ones hidden until asked for. It refreshes every 30 s while checks run, and a click on a check opens its page. When GitHub refuses check runs to the token (a fine-grained token without the Checks permission), the tab reads the GitHub Actions jobs instead, which needs read access to Actions and Commit statuses; required checks are then matched by name and other apps' checks are missing. When a merge conflict keeps GitHub from running the workflows (in a stack, often a layer further down), the tab says so and names the pull request to fix.
- Close a pull request, and delete its branch.

**Light on GitHub**
- Each GitHub account has its own local queue, drafts, and file cache. A previously verified credential opens that account’s cached data offline.
- A cached file set at the same pull request timestamp opens locally. When the timestamp changes, Quarterdeck checks the commits. Paged downloads check both commits again before saving. Expanding context fetches the selected file. The first nonempty **Contents** query can fetch every uncached changed file at the displayed revision. Later searches reuse cached blobs.

Line notes retain the original diff excerpt and commit pair. After a push or rebase, outdated drafts stay in the Review panel. Use **Copy draft** to recover the text, recreate the comment on the current line, and remove the outdated draft before submitting. Merges and GitHub reviews use the head commit displayed in the diff.

## Install

Download `Quarterdeck-<version>.dmg` from the [latest release](https://github.com/plucked/quarterdeck/releases/latest), open it and drag Quarterdeck into Applications. It needs a Mac with Apple silicon and macOS 13 or later; it is signed and notarized, so it opens like any other app.

**Signing in.** Quarterdeck checks `GITHUB_TOKEN`, the token saved in Keychain, then the [GitHub CLI](https://cli.github.com) login (`gh auth login`). To save a token in Keychain, open Settings → GitHub, paste a [personal access token](https://github.com/settings/tokens/new?scopes=repo,read:org&description=Quarterdeck) with the `repo` and `read:org` scopes and click Sign in: it is checked with GitHub, saved in your Keychain, and the app restarts with it.

**Updates.** Quarterdeck looks for a new version shortly after launch and every few hours, downloads and checks it in the background (it must be signed by the same developer and notarized), and installs it when you quit. To install it at once, click **Restart to update** in the top bar, or in Settings → Updates, which also shows what's new. Quarterdeck → Check for Updates… checks right away. Updates need the app to be in a folder you can write to, such as Applications.

## Run it from source

You need macOS, [Rust](https://rustup.rs) (stable; `rust-toolchain.toml` picks it), [Git LFS](https://git-lfs.com) for the intro movie (without it the app starts without the intro), and access to GitHub through either the [GitHub CLI](https://cli.github.com) or a token:

```bash
gh auth login              # or: export GITHUB_TOKEN=<a token with repo access>
cargo run
# Open immediately for testing, without the startup splash:
cargo run -- --no-splash
```

Quarterdeck uses `GITHUB_TOKEN` when it is set, then a token saved in Settings → GitHub, then the GitHub CLI's login (found on `PATH` or where Homebrew installs it). Without a credential, Quarterdeck opens a separate signed-out profile. Builds from source don't update themselves.

Use `--no-splash` for UI testing and visual checks: `cargo run -- --no-splash`, or `target/debug/Quarterdeck.app/Contents/MacOS/Quarterdeck --no-splash` for a development bundle. Launch with the flag before attaching UI automation, including after a restart; querying a stopped app can launch it without arguments. Keep only one development instance running. Omit the flag only when testing the startup movie or its fade transition.

### As a Mac app

```bash
packaging/macos/bundle.sh               # builds target/bundle/Quarterdeck.app (Apple silicon)
```

It is signed for this Mac only; releases are signed and notarized by the release script.

### Releasing

Use `$release` in Codex or `/release` in Claude Code. Both follow the [same release workflow](.claude/skills/release/SKILL.md) and accept an optional `patch`, `minor`, `major`, or exact version.

Releases are built, signed, notarized and published from a Mac with the Developer ID certificate, no CI:

```bash
packaging/macos/release.sh --dry-run    # build and sign only, to try it
packaging/macos/release.sh              # release the version in Cargo.toml
```

Bump `version` under `[workspace.package]` in `Cargo.toml`, commit and push, then run the script. It builds the app, signs it (Developer ID, hardened runtime), has Apple notarize the app and the disk image, writes the release notes from the `feat:` and `fix:` commits since the last release (or takes `--notes FILE`), and publishes the GitHub release `v<version>` with the zip, the disk image and `latest.json`, which running apps read to update. The script's header lists the one-time setup (the notary credentials).

### With Devbox

With [Devbox](https://www.jetify.com/devbox), the tools come pinned in a shell of their own (Rust through `rustup`, bacon, the GitHub CLI, SQLite); Xcode's command line tools still have to be installed on the Mac:

```bash
devbox run app             # build and start Quarterdeck
devbox run dev             # rebuild and relaunch on every save (bacon)
devbox run check           # format, lint, test and docs checks
devbox shell               # a shell with the tools, for anything else
```

The first run installs Nix if it is missing (Devbox asks for your password) and fetches the tools, at the versions `devbox.lock` pins.

### Working on it

For working on Quarterdeck itself, [bacon](https://dystroy.org/bacon) rebuilds and relaunches on every save (as a small app bundle, so it has its icon and name), and the app reopens where it was:

```bash
bacon
```

`bacon gallery` does the same and opens the brief gallery each time, for working on how briefs look.

## Keyboard

| Keys | Action |
|---|---|
| ⌘1 / ⌘2 / ⌘3 / ⌘4 | Mine / To review / Others / Pinned |
| ⌘R | Refresh |
| ⌘F | Find in the diff (every shown file) |
| ⌘K | Search the queue, or open a pull request by number or link (in a comment editor: insert a link) |
| ⌘↩ | In a comment editor: add to the review (or save the note) |
| ⇧⌘↩ | In a GitHub comment or reply editor: post it right away (Comment now / Reply now) |
| ] / [ | Next / previous file |
| v | Mark the current file viewed and go to the next |
| } / { | Next / previous stack layer |
| c | Layer ↔ combined stack review |
| p | Pin or unpin the selected pull request |
| ⌘B | Show or hide the side panel |
| ⌃⌘S | Show or hide the sidebar |
| ⇧⌘F | Toggle Focus Mode |
| ⌘, | Settings |

## Data

Quarterdeck keeps the queue, review notes, viewed marks, and preferences for each verified GitHub account in `~/Library/Application Support/Quarterdeck/accounts/<account-id>.sqlite`. Rotating a token for the same account opens the same database. Signing out opens a separate profile. Settings → GitHub shows cache usage and can clear fetched data.

`cargo run`, `devbox run app`, and the debug app bundle use `Quarterdeck Dev/accounts/`. An explicit `cargo run --release` uses the installed app’s data directory and can migrate its schema beyond the version an older release understands.

Earlier versions kept one `cache.sqlite` without an account identifier. Quarterdeck preserves that file and starts fresh account profiles. To recover a legacy database that you know belongs entirely to one account, quit Quarterdeck and back up both databases with SQLite’s backup command. Restore the legacy backup to that account’s profile only if you intend to replace its current local data. Reopening Quarterdeck migrates the restored notes and guides. Legacy line notes with no recorded revision appear as outdated.

## License

Quarterdeck's original code and assets are released under the [Unlicense](LICENSE). You can use, copy, modify, redistribute, and sell them for any purpose, with no attribution required.

Third-party dependencies and bundled assets retain their own licenses, including [JetBrains Mono](crates/app/assets/fonts/JetBrainsMono-OFL.txt), [Schibsted Grotesk](crates/app/assets/fonts/SchibstedGrotesk-OFL.txt), [Octicons](crates/app/assets/icons/LICENSE-octicons.txt), and [Material Icon Theme](crates/app/assets/icons/LICENSE-material-icon-theme.txt).
