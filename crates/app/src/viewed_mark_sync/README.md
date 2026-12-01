# viewed_mark_sync

Sends the viewed marks the user sets in Quarterdeck to GitHub's own per-viewer "Viewed" checkboxes, one way. It owns the queue of marks waiting to be sent, outlives the open pull request (switching or closing a review does not drop pending marks), coalesces bursts (the latest wish for a file wins, so Undo and bulk actions cost little), and decides in one place what a send's outcome means: done, wait and retry after throttling, or give up and show the error.

It does not decide whether a mark should go to GitHub at all; the detail view does that (the setting, a signed-in client, a single pull request rather than a combined review). It does not save marks locally (`ui_state` does), read GitHub's viewed state back, or keep the queue across restarts.
