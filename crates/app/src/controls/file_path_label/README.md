# file_path_label

A file path shown on one line where the file name matters most. When the row is too narrow, the old path of a rename (only its directory when the name did not change) gives way first, then the directory, each shortened from its start behind an ellipsis at a folder boundary and kept against the name, so the folders nearest the file stay readable (`…/widgets/gadget.rs`); the name is cut at its end only when it alone is wider than the row. The whole path shows in a tooltip.

gpui can only put an ellipsis at the end of a text, so the text before the name is shaped when the label renders and painted from a canvas at the width the layout gives it. The decision of what fits is a plain function of measured widths, tested without a window. Splitting a path into directory and name is the app-wide `file_path_parts`, not this folder's. The label knows nothing about pull requests: callers hand it a path and an id.
