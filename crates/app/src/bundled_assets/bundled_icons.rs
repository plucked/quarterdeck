//! `BundledIcons`: the app's asset source, serving the SVG icons built into
//! the binary to gpui's `svg()` element (single-color icons tinted by the
//! text color) and to `img()` (the file tree's full-color file icons).

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

use super::file_icon_svgs::{file_icon_paths, file_icon_svg};

/// One bundled Markdown toolbar icon, addressed by the same name as its asset.
macro_rules! format_icon {
    ($name:literal) => {
        (
            concat!("icons/format-", $name, ".svg"),
            include_bytes!(concat!("../../assets/icons/format-", $name, ".svg")),
        )
    };
}

/// Every bundled icon: its asset path and its SVG.
const ICONS: &[(&str, &[u8])] = &[
    format_icon!("bold"),
    format_icon!("italic"),
    format_icon!("code"),
    format_icon!("link"),
    format_icon!("heading"),
    format_icon!("strike"),
    format_icon!("block"),
    format_icon!("quote"),
    format_icon!("bullets"),
    format_icon!("numbered"),
    format_icon!("checklist"),
    (
        "icons/check.svg",
        include_bytes!("../../assets/icons/check.svg"),
    ),
    (
        "icons/file-group.svg",
        include_bytes!("../../assets/icons/file-group.svg"),
    ),
    (
        "icons/filter.svg",
        include_bytes!("../../assets/icons/filter.svg"),
    ),
    (
        "icons/github.svg",
        include_bytes!("../../assets/icons/github.svg"),
    ),
    (
        "icons/pin.svg",
        include_bytes!("../../assets/icons/pin.svg"),
    ),
    (
        "icons/reset.svg",
        include_bytes!("../../assets/icons/reset.svg"),
    ),
    (
        "icons/search.svg",
        include_bytes!("../../assets/icons/search.svg"),
    ),
    (
        "icons/sparkle.svg",
        include_bytes!("../../assets/icons/sparkle.svg"),
    ),
    (
        "icons/sync.svg",
        include_bytes!("../../assets/icons/sync.svg"),
    ),
    (
        "icons/warning.svg",
        include_bytes!("../../assets/icons/warning.svg"),
    ),
];

/// Serves the icons compiled into the binary (`assets/icons`, the file
/// icons under `icons/files/`); any other path has no asset.
pub struct BundledIcons;

impl AssetSource for BundledIcons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let svg = ICONS
            .iter()
            .find(|(icon_path, _)| *icon_path == path)
            .map(|(_, svg)| *svg)
            .or_else(|| file_icon_svg(path));
        Ok(svg.map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .map(|(icon_path, _)| *icon_path)
            .chain(file_icon_paths())
            .filter(|icon_path| icon_path.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}
