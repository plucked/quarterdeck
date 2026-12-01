use super::file_listing::FileListing;
use super::numbered_listing::numbered_listing;
use super::studio_request::StudioRequest;

/// The most diff text a change prompt carries (about 75k tokens); files past
/// it are named only, and the prompt says where their diff can be read.
const MAX_LISTED_DIFF_CHARS: usize = 300_000;

/// How much a file's diff is worth to the agent when the budget forces a
/// choice: the code first, then documentation, then tooling under
/// dot-folders (`.github`, `.claude`), which tree order would put first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ListingPriority {
    Code,
    Documentation,
    Tooling,
}

impl ListingPriority {
    /// The priority of the file at `path`.
    fn of(path: &str) -> Self {
        let is_tooling = path.split('/').any(|segment| segment.starts_with('.'));
        let is_documentation = [".md", ".txt", ".rst", ".adoc"]
            .iter()
            .any(|extension| path.to_ascii_lowercase().ends_with(extension));
        match (is_tooling, is_documentation) {
            (true, _) => Self::Tooling,
            (false, true) => Self::Documentation,
            (false, false) => Self::Code,
        }
    }
}

/// A file's numbered diff, and whether the message's budget holds it.
pub(crate) struct BudgetedListing {
    pub(crate) listing: String,
    pub(crate) is_listed: bool,
}

impl BudgetedListing {
    /// Each file's numbered diff (`None` for a file without one), in the
    /// request's order, marked listed while the budget holds it: code first,
    /// then documentation, then tooling, each class in tree order.
    pub(crate) fn for_request(request: &StudioRequest) -> Vec<Option<Self>> {
        // Spend the budget by priority, keeping tree order inside each class.
        let mut by_priority: Vec<usize> = (0..request.files.len()).collect();
        by_priority.sort_by_key(|&index| ListingPriority::of(&request.files[index].path));
        let mut listings: Vec<Option<Self>> = request.files.iter().map(|_| None).collect();
        let mut listed_chars = 0;
        for index in by_priority {
            let FileListing::Diff(diff) = &request.files[index].listing else {
                continue;
            };
            // A diff that does not fit is still numbered, for the tools that page it.
            let listing = numbered_listing(diff);
            let is_listed = listed_chars + listing.len() <= MAX_LISTED_DIFF_CHARS;
            if is_listed {
                listed_chars += listing.len();
            }
            listings[index] = Some(Self { listing, is_listed });
        }
        listings
    }
}
