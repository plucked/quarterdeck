# Pull request detail interaction tests

These scenarios render a pull request from an isolated cache and exercise it through GPUI mouse and keyboard input. They cover Find in wrapped diffs and across files (counting every file, crossing and wrapping, typing never unfolding while Return does, a viewed file staying viewed, Hide viewed dropping matches without touching a hidden file's fold, settings changes keeping the selection on its line, guided step scope, a folded guided member unfolding once on Return, a tab switch closing it), the Large diffs setting folding and unfolding an open review, a viewed file whose patch changed in a new version losing its mark and saying so, search focus in the review queue, and single-line and range comments in both split gutters. Split comment scenarios check actual GitHub coordinates on shared context, changed lines and folded whitespace replacements.

Run them with `cargo test -p quarterdeck pull_request_detail::tests`.
