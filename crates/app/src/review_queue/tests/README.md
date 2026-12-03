# Review queue scenario tests

These scenarios open the review queue in a test window, offline, from an isolated cache, and drive it through GPUI keyboard and mouse input. They cover the queue's search field: typing narrows every tab and their counts without touching the selection, cmd-k puts the keys in the field, Escape clears the query and then hands the keys back, Return selects the first match or tries the first "Open …" row (offline it says GitHub is not connected), the Opened group atop the tabs (filtered by the search, selected as opened, removed with its ×, the removal saved), and the pins: a row's pin and `p` pin, cmd-4 shows the Pinned tab in pin order, unpinning, a pinned opened one leaving the Opened group, refreshes and merges reaching the pinned copies, a selection only a pin holds staying selected, the saved tab and selection restored, a pin without a cached row read into place, and the cap.

The pure rules the views rely on (matching, references, the Opened list, what survives a refresh) are tested beside their own types; these tests only check that the view wires them together.

Run them with `cargo test -p quarterdeck review_queue::tests`.
