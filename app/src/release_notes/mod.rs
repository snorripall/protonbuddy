//! Structured release notes shared by the in-app modal and GitHub markdown.
//!
//! Canonical data lives in `app/data/release_notes.json` (bundled). Keep
//! `docs/releases/<version>.md` in the same human voice for GitHub Releases
//! (`scripts/publish-linux-release.sh` prepends that file when present).

mod load;
mod markdown;
mod schema;

pub use load::{bundled_catalog, load_catalog, load_catalog_from, parse_catalog};
pub use markdown::{
    format_display_date, format_month_year, format_short_date, github_markdown_for_version,
    month_key, render_github_markdown,
};
pub use schema::{CategoryKind, NoteCategory, ReleaseCatalog, ReleaseEntry, SCHEMA_VERSION};

/// Strip a leading `v` from GitHub tags (`v0.1.3` → `0.1.3`).
pub fn normalize_release_version(tag_or_version: &str) -> String {
    let trimmed = tag_or_version.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
        .to_string()
}

impl ReleaseCatalog {
    /// True when the catalog has a release matching `tag_or_version` (with or without `v`).
    pub fn contains_version(&self, tag_or_version: &str) -> bool {
        let version = normalize_release_version(tag_or_version);
        self.releases.iter().any(|r| r.version == version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_parses_and_orders_newest_first() {
        let catalog = bundled_catalog().expect("bundled release notes parse");
        assert_eq!(catalog.schema_version, SCHEMA_VERSION);
        assert!(!catalog.releases.is_empty());
        assert_eq!(catalog.releases[0].version, "0.1.3");
        let versions: Vec<_> = catalog
            .releases
            .iter()
            .map(|r| r.version.as_str())
            .collect();
        let mut sorted = versions.clone();
        sorted.sort_by(|a, b| cmp_version_desc(a, b));
        assert_eq!(versions, sorted);
    }

    #[test]
    fn github_markdown_uses_human_voice() {
        let catalog = bundled_catalog().unwrap();
        let md = github_markdown_for_version(&catalog, "0.1.3").expect("0.1.3 notes");
        assert!(md.contains("# ProtonBuddy 0.1.3"));
        assert!(md.contains("### New"));
        assert!(md.contains("### Update"));
        assert!(md.contains("### Bug fix"));
        assert!(md.contains("Linux: Check for updates on startup"));
        assert!(!md.contains("What's Changed"));
        assert!(!md.contains("@snorripall"));
    }

    #[test]
    fn category_kinds_expose_white_text_fills() {
        assert_eq!(CategoryKind::Update.pill_fill_rgb(), 0x00ab67);
        assert_eq!(CategoryKind::BugFix.pill_fill_rgb(), 0xc43d5a);
        assert_eq!(CategoryKind::New.pill_fill_rgb(), 0x0099ad);
        assert_eq!(CategoryKind::Breaking.pill_fill_rgb(), 0xb37a00);
        assert_eq!(CategoryKind::Update.accent_rgb(), 0x00ff9d);
    }

    #[test]
    fn normalize_and_contains_version() {
        assert_eq!(normalize_release_version("v0.1.3"), "0.1.3");
        assert_eq!(normalize_release_version("0.1.3"), "0.1.3");
        let catalog = bundled_catalog().unwrap();
        assert!(catalog.contains_version("v0.1.3"));
        assert!(catalog.contains_version("0.1.0"));
        assert!(!catalog.contains_version("v9.9.9"));
    }

    fn cmp_version_desc(a: &str, b: &str) -> std::cmp::Ordering {
        fn parts(v: &str) -> Vec<u64> {
            v.split(|c: char| !c.is_ascii_digit())
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse().ok())
                .collect()
        }
        parts(b).cmp(&parts(a))
    }
}
