//! The File tree tab's rows: directory listings flattened for drawing (spec: `file-tree-tab.tsx` `buildNodes`).

use std::collections::{BTreeMap, BTreeSet};

/// One entry of a directory listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// The entry's path from the repository root ("src/app/main.rs").
    pub path: String,
    pub is_dir: bool,
}

/// One visible row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    /// The last path segment.
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
    /// A folder whose listing has not arrived: its children cannot show yet.
    pub loading: bool,
}

/// The listing of the root folder is keyed by the empty path.
pub const ROOT: &str = "";

/// The last segment of a path.
pub fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Folders before files, each group by name without regard to case.
fn ordered(listing: &[Node]) -> Vec<&Node> {
    let mut nodes: Vec<&Node> = listing.iter().collect();
    nodes.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| leaf(&a.path).to_lowercase().cmp(&leaf(&b.path).to_lowercase()))
    });
    nodes
}

/// The visible rows: the root listing, and under each expanded folder its own listing, depth first.
pub fn flatten(listings: &BTreeMap<String, Vec<Node>>, expanded: &BTreeSet<String>) -> Vec<Row> {
    let mut rows = Vec::new();
    push_directory(listings, expanded, ROOT, 0, &mut rows);
    rows
}

fn push_directory(
    listings: &BTreeMap<String, Vec<Node>>,
    expanded: &BTreeSet<String>,
    directory: &str,
    depth: usize,
    rows: &mut Vec<Row>,
) {
    // 1. A directory without a listing yet has no rows.
    let Some(listing) = listings.get(directory) else {
        return;
    };
    for node in ordered(listing) {
        let open = node.is_dir && expanded.contains(&node.path);
        rows.push(Row {
            path: node.path.clone(),
            name: leaf(&node.path).to_owned(),
            depth,
            is_dir: node.is_dir,
            expanded: open,
            loading: open && !listings.contains_key(&node.path),
        });
        // 2. An expanded folder shows its children right under it.
        if open {
            push_directory(listings, expanded, &node.path, depth + 1, rows);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(path: &str, is_dir: bool) -> Node {
        Node {
            path: path.to_owned(),
            is_dir,
        }
    }

    // Reference picture 006: the root lists `docs`, `src` (folders) and then `README.md`, although git lists `README.md` first.
    #[test]
    fn folders_come_before_files_each_sorted_by_name() {
        let mut listings = BTreeMap::new();
        listings.insert(
            ROOT.to_owned(),
            vec![
                node("README.md", false),
                node("src", true),
                node("Zed.md", false),
                node("docs", true),
            ],
        );
        let rows = flatten(&listings, &BTreeSet::new());
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["docs", "src", "README.md", "Zed.md"]);
        assert!(rows.iter().all(|r| r.depth == 0 && !r.expanded));
    }

    // Spec `buildNodes`: an expanded folder's children follow it, one level deeper; one that has no listing yet is "loading".
    #[test]
    fn an_expanded_folder_shows_its_children_one_level_deeper() {
        let mut listings = BTreeMap::new();
        listings.insert(ROOT.to_owned(), vec![node("src", true), node("docs", true)]);
        listings.insert(
            "src".to_owned(),
            vec![node("src/lib.rs", false), node("src/util", true)],
        );
        let expanded: BTreeSet<String> = ["src".to_owned(), "docs".to_owned()].into();
        let rows = flatten(&listings, &expanded);
        let shape: Vec<(&str, usize, bool)> = rows
            .iter()
            .map(|r| (r.path.as_str(), r.depth, r.loading))
            .collect();
        assert_eq!(
            shape,
            [
                ("docs", 0, true),
                ("src", 0, false),
                ("src/util", 1, false),
                ("src/lib.rs", 1, false)
            ]
        );
        assert!(rows[1].expanded && rows[0].expanded);
    }

    #[test]
    fn a_leaf_is_the_last_path_segment() {
        assert_eq!(leaf("a/b/c.txt"), "c.txt");
        assert_eq!(leaf("c.txt"), "c.txt");
    }
}
