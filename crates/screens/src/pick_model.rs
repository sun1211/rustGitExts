//! The decisions behind the "Open repositories" dialog, apart from its drawing (spec: `dialogs/pick-repositories.view-logic.ts`, convention
//! §8.3): what starts selected, what the filter shows, what to tell the person when the search was cut short, and what "Open" opens.
//!
//! The 10 unit tests of `apps/desktop/test/pick-repositories-view-logic.test.ts` are ported one to one (same names, same values).

use std::collections::BTreeSet;

use gx_feature_workspace::FoundRepo;

/// Up to this many found repositories start selected ("import this whole folder"); a bigger folder starts empty
/// (`PICK_PRESELECT_MAX`).
pub const PICK_PRESELECT_MAX: usize = 50;

/// A small folder starts fully selected; a big one starts empty, so "Open" never means "open a thousand repositories".
pub fn initial_selection(repositories: &[FoundRepo]) -> BTreeSet<String> {
    // 1. Bigger than the limit: nothing is ticked.
    if repositories.len() > PICK_PRESELECT_MAX {
        return BTreeSet::new();
    }
    // 2. Otherwise all of them are.
    repositories.iter().map(|r| r.path.clone()).collect()
}

/// The repositories whose name or path contains every word of `filter`, ignoring case.
pub fn filter_repositories<'a>(repositories: &'a [FoundRepo], filter: &str) -> Vec<&'a FoundRepo> {
    // 1. The words of the filter, lower-cased (`split(/\s+/)` without the empty ones).
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    // 2. No words: the box is empty or blank, so everything shows.
    if words.is_empty() {
        return repositories.iter().collect();
    }
    // 3. A repository shows when its name and path, as one text, hold every word.
    repositories
        .iter()
        .filter(|repo| {
            let text = format!("{} {}", repo.name, repo.path).to_lowercase();
            words.iter().all(|word| text.contains(word.as_str()))
        })
        .collect()
}

/// Why the list may be incomplete, in words the person can act on; `None` when the scan read everything. `truncated_by` is the limit the
/// scan reports: `results`, `folders` or `time`.
pub fn truncation_message(truncated_by: Option<&str>) -> Option<&'static str> {
    match truncated_by {
        Some("results") => Some("This folder holds more repositories than can be listed. Choose a more specific folder to see the rest."),
        Some("folders") => Some("The folder is very large, so the search stopped before reading all of it. Choose a more specific folder to see the rest."),
        Some("time") => Some("The search took too long and was stopped before reading the whole folder. Choose a more specific folder to see the rest."),
        // A scan that read everything, or a limit this screen has no words for, says nothing.
        _ => None,
    }
}

/// "5 were found", or "at least 5 were found" when the search stopped early and only knows a lower bound.
pub fn found_label(count: usize, truncated_by: Option<&str>) -> String {
    if count == 1 {
        return "1 was found".to_owned();
    }
    // Any limit that ended the scan means the count is only a lower bound.
    let prefix = if truncated_by.is_some() { "at least " } else { "" };
    format!("{prefix}{count} were found")
}

/// The OK button's label: "Open", or "Open 3 repositories" from two on (`getOpenLabel`).
pub fn open_label(selected: usize) -> String {
    if selected > 1 {
        return format!("Open {selected} repositories");
    }
    "Open".to_owned()
}

/// The paths "Open" opens, in list order and not in the order they were ticked, so the first listed repository is the one left active.
pub fn paths_to_open(repositories: &[FoundRepo], selected: &BTreeSet<String>) -> Vec<String> {
    repositories
        .iter()
        .filter(|repo| selected.contains(&repo.path))
        .map(|repo| repo.path.clone())
        .collect()
}

/// "Select all" / "Select none": ticks or clears the repositories the filter shows now and leaves the others as they are
/// (`setVisibleSelected`).
pub fn set_visible_selected(selected: &mut BTreeSet<String>, visible: &[&FoundRepo], checked: bool) {
    for repo in visible {
        if checked {
            selected.insert(repo.path.clone());
        } else {
            selected.remove(&repo.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repos(count: usize) -> Vec<FoundRepo> {
        (0..count)
            .map(|index| FoundRepo {
                path: format!("/work/group/repo-{index}"),
                name: format!("repo-{index}"),
            })
            .collect()
    }

    fn found(path: &str, name: &str) -> FoundRepo {
        FoundRepo {
            path: path.to_owned(),
            name: name.to_owned(),
        }
    }

    fn list() -> Vec<FoundRepo> {
        vec![
            found("/work/acme/api", "api"),
            found("/work/acme/web", "web"),
            found("/work/globex/api", "api"),
        ]
    }

    fn paths(found: &[&FoundRepo]) -> Vec<String> {
        found.iter().map(|r| r.path.clone()).collect()
    }

    // ---- getInitialSelection

    #[test]
    fn starts_a_small_folder_fully_selected_the_common_intent_is_to_import_it_whole() {
        let expected: BTreeSet<String> = ["/work/group/repo-0", "/work/group/repo-1", "/work/group/repo-2"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(initial_selection(&repos(3)), expected);
    }

    #[test]
    fn keeps_everything_selected_at_exactly_the_preselect_limit() {
        assert_eq!(
            initial_selection(&repos(PICK_PRESELECT_MAX)).len(),
            PICK_PRESELECT_MAX
        );
    }

    #[test]
    fn starts_a_bigger_folder_empty_so_open_never_silently_means_opening_hundreds() {
        assert_eq!(initial_selection(&repos(PICK_PRESELECT_MAX + 1)).len(), 0);
    }

    // ---- filterRepositories

    #[test]
    fn shows_everything_for_an_empty_or_blank_filter() {
        let list = list();
        assert_eq!(filter_repositories(&list, "").len(), 3);
        assert_eq!(filter_repositories(&list, "   ").len(), 3);
    }

    #[test]
    fn matches_the_name_or_the_path_ignoring_case() {
        let list = list();
        assert_eq!(
            paths(&filter_repositories(&list, "ACME")),
            vec!["/work/acme/api", "/work/acme/web"]
        );
    }

    #[test]
    fn requires_every_word_to_match() {
        let list = list();
        assert_eq!(
            paths(&filter_repositories(&list, "globex api")),
            vec!["/work/globex/api"]
        );
        assert!(filter_repositories(&list, "globex web").is_empty());
    }

    // ---- getTruncationMessage

    #[test]
    fn says_nothing_when_the_scan_read_everything() {
        assert_eq!(truncation_message(None), None);
    }

    #[test]
    fn explains_each_limit_and_tells_the_user_what_to_do() {
        for limit in ["results", "folders", "time"] {
            assert!(truncation_message(Some(limit))
                .unwrap()
                .contains("more specific folder"));
        }
        assert!(truncation_message(Some("results"))
            .unwrap()
            .contains("more repositories than can be listed"));
        assert!(truncation_message(Some("time")).unwrap().contains("too long"));
    }

    // ---- getFoundLabel

    #[test]
    fn counts_a_complete_scan_exactly() {
        assert_eq!(found_label(5, None), "5 were found");
        assert_eq!(found_label(1, None), "1 was found");
    }

    #[test]
    fn gives_only_a_lower_bound_for_a_scan_that_stopped_early() {
        assert_eq!(found_label(1000, Some("results")), "at least 1000 were found");
    }

    // ---- what the dialog adds around that logic (the e2e `open-parent-folder` cases rely on it)

    #[test]
    fn the_ok_label_counts_from_two_repositories_on() {
        assert_eq!(open_label(0), "Open");
        assert_eq!(open_label(1), "Open");
        assert_eq!(open_label(2), "Open 2 repositories");
        assert_eq!(open_label(3), "Open 3 repositories");
    }

    #[test]
    fn opens_the_ticked_repositories_in_list_order_not_in_ticking_order() {
        let list = list();
        let mut selected = BTreeSet::new();
        selected.insert("/work/globex/api".to_owned());
        selected.insert("/work/acme/api".to_owned());
        assert_eq!(
            paths_to_open(&list, &selected),
            vec!["/work/acme/api", "/work/globex/api"]
        );
    }

    #[test]
    fn select_all_and_none_act_only_on_what_the_filter_shows() {
        let list = list();
        let mut selected = initial_selection(&list);
        let visible = filter_repositories(&list, "acme");
        set_visible_selected(&mut selected, &visible, false);
        // Only the repository the filter hid stays ticked.
        assert_eq!(
            selected.iter().cloned().collect::<Vec<_>>(),
            vec!["/work/globex/api"]
        );
        set_visible_selected(&mut selected, &visible, true);
        assert_eq!(selected.len(), 3);
    }
}
