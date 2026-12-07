use super::schema::{ReleaseCatalog, ReleaseEntry};

/// Render the full catalog as GitHub-flavored markdown (newest first).
pub fn render_github_markdown(catalog: &ReleaseCatalog) -> String {
    let mut out = String::new();
    for (i, release) in catalog.releases.iter().enumerate() {
        if i > 0 {
            out.push_str("\n---\n\n");
        }
        out.push_str(&render_release(release));
    }
    out
}

/// Render a single version, or `None` when it is missing from the catalog.
pub fn github_markdown_for_version(catalog: &ReleaseCatalog, version: &str) -> Option<String> {
    catalog
        .releases
        .iter()
        .find(|r| r.version == version)
        .map(render_release)
}

fn render_release(release: &ReleaseEntry) -> String {
    let mut out = format!(
        "# ProtonBuddy {}\n\n_{}_\n\n",
        release.version,
        format_display_date(&release.date)
    );
    for category in &release.categories {
        if category.items.is_empty() {
            continue;
        }
        out.push_str(&format!("### {}\n\n", category.kind.markdown_heading()));
        for item in &category.items {
            out.push_str("- ");
            out.push_str(item.trim());
            out.push('\n');
        }
        out.push('\n');
    }
    out
}

/// `2026-12-05` → `December 5, 2026`
pub fn format_display_date(iso: &str) -> String {
    let Some((year, month, day)) = parse_ymd(iso) else {
        return iso.to_string();
    };
    format!("{} {}, {}", month_name(month), day, year)
}

/// `2026-12-05` → `Dec 5, 2026`
pub fn format_short_date(iso: &str) -> String {
    let Some((year, month, day)) = parse_ymd(iso) else {
        return iso.to_string();
    };
    format!("{} {}, {}", month_abbr(month), day, year)
}

/// `2026-12-05` → `December 2026`
pub fn format_month_year(iso: &str) -> String {
    let Some((year, month, _)) = parse_ymd(iso) else {
        return iso.to_string();
    };
    format!("{} {}", month_name(month), year)
}

/// Grouping key `YYYY-MM` for sidebar sticky headers.
pub fn month_key(iso: &str) -> String {
    iso.get(..7).unwrap_or(iso).to_string()
}

fn parse_ymd(iso: &str) -> Option<(u32, u32, u32)> {
    let mut parts = iso.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    Some((year, month, day))
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Unknown",
    }
}

fn month_abbr(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => "???",
    }
}
