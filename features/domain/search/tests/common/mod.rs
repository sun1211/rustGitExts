//! A fake [`History`] that behaves like a real history for the reads search performs, the port of `$SRC`
//! `FakeHistoryRepository`: it answers `live_ids` (with a max count and path filter), `read_window` (with a max
//! count) and `read_ids` from a list of commits, newest first, in two batches (so a consumer that handles only the
//! first batch is caught), and records every call.
// Why: shared test helper; not every test file uses every item.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;

use gx_feature_search::History;
use gx_git_model::{parse_object_id, GitRef, GitRevision, RefKind, SearchRequest, SearchScope};

/// What a test says about one commit; everything else is filled in.
#[derive(Clone, Default)]
pub struct Spec {
    pub subject: String,
    pub body: Option<String>,
    pub author: Option<String>,
    pub author_email: Option<String>,
    pub time: Option<i64>,
    pub paths: Vec<String>,
}

pub fn spec(subject: &str) -> Spec {
    Spec {
        subject: subject.to_owned(),
        ..Spec::default()
    }
}

impl Spec {
    pub fn body(mut self, body: &str) -> Self {
        self.body = Some(body.to_owned());
        self
    }
    pub fn author(mut self, author: &str) -> Self {
        self.author = Some(author.to_owned());
        self
    }
    pub fn email(mut self, email: &str) -> Self {
        self.author_email = Some(email.to_owned());
        self
    }
    pub fn time(mut self, time: i64) -> Self {
        self.time = Some(time);
        self
    }
    pub fn paths(mut self, paths: &[&str]) -> Self {
        self.paths = paths.iter().map(|p| (*p).to_owned()).collect();
        self
    }
}

/// The 40-hex id of the n-th fake commit.
pub fn id(n: u64) -> String {
    format!("{n:040x}")
}

fn revision(n: u64, spec: &Spec) -> GitRevision {
    let has_body = spec.body.as_deref().is_some_and(|b| !b.is_empty());
    let time = spec.time.unwrap_or(n as i64);
    let author = spec.author.clone().unwrap_or_else(|| "Alex Author".into());
    let email = spec
        .author_email
        .clone()
        .unwrap_or_else(|| "alex@example.com".into());
    GitRevision {
        object_id: parse_object_id(&id(n)).unwrap(),
        refs: vec![],
        parent_ids: None,
        tree_id: None,
        author: Some(author.as_str().into()),
        author_email: Some(email.as_str().into()),
        author_unix_time: time,
        committer: Some(author.into()),
        committer_email: Some(email.into()),
        commit_unix_time: time,
        subject: spec.subject.clone(),
        // Like the real parser: a body is stored (with the subject as its first line) only for multi-line messages.
        body: has_body.then(|| format!("{}\n\n{}", spec.subject, spec.body.clone().unwrap_or_default())),
        has_multi_line_message: has_body,
        is_body_truncated: false,
        notes: None,
        is_autostash: false,
        reflog_selector: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    LiveIds {
        all: bool,
        max: usize,
        paths: Vec<String>,
    },
    Window {
        all: bool,
        max: usize,
    },
    Ids(Vec<String>),
    Refs,
}

#[derive(Default)]
pub struct Fake {
    /// Newest first: (number, revision, paths).
    commits: RefCell<Vec<(u64, GitRevision, Vec<String>)>>,
    pub refs: RefCell<Vec<GitRef>>,
    pub calls: RefCell<Vec<Call>>,
    /// Makes `live_ids` answer "no commits" like an unborn branch, and `read_*` fail if reached.
    pub unborn: RefCell<bool>,
}

impl Fake {
    /// `specs[0]` is the newest commit and gets the highest number.
    pub fn with(specs: &[Spec]) -> Self {
        let fake = Self::default();
        fake.set_commits(specs);
        fake
    }

    pub fn set_commits(&self, specs: &[Spec]) {
        let total = specs.len() as u64;
        *self.commits.borrow_mut() = specs
            .iter()
            .enumerate()
            .map(|(index, s)| {
                let n = total - index as u64;
                (n, revision(n, s), s.paths.clone())
            })
            .collect();
    }

    /// Adds a new tip, numbered after the current newest commit; returns its id.
    pub fn push(&self, spec: &Spec) -> String {
        let n = self.commits.borrow().first().map_or(0, |c| c.0) + 1;
        self.commits
            .borrow_mut()
            .insert(0, (n, revision(n, spec), spec.paths.clone()));
        id(n)
    }

    /// Drops the commit with `n`, as a rebase or branch deletion would.
    pub fn remove(&self, n: u64) {
        self.commits.borrow_mut().retain(|c| c.0 != n);
    }

    pub fn windows(&self) -> Vec<Call> {
        self.calls
            .borrow()
            .iter()
            .filter(|c| matches!(c, Call::Window { .. }))
            .cloned()
            .collect()
    }
    pub fn id_reads(&self) -> Vec<Vec<String>> {
        self.calls
            .borrow()
            .iter()
            .filter_map(|c| {
                if let Call::Ids(ids) = c {
                    Some(ids.clone())
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn reads(&self) -> usize {
        self.calls
            .borrow()
            .iter()
            .filter(|c| matches!(c, Call::Window { .. } | Call::Ids(_)))
            .count()
    }
    pub fn lists(&self) -> usize {
        self.calls
            .borrow()
            .iter()
            .filter(|c| matches!(c, Call::LiveIds { .. }))
            .count()
    }
}

fn batches(selected: Vec<GitRevision>, sink: &mut dyn FnMut(Vec<GitRevision>) -> bool) {
    // Two batches, so a consumer that only handled the first batch would be caught.
    let half = selected.len().div_ceil(2);
    let (first, second) = selected.split_at(half);
    if sink(first.to_vec()) {
        sink(second.to_vec());
    }
}

impl History for Fake {
    fn live_ids(&self, all: bool, max: usize, paths: &[String]) -> Result<Vec<String>, String> {
        self.calls.borrow_mut().push(Call::LiveIds {
            all,
            max,
            paths: paths.to_vec(),
        });
        if *self.unborn.borrow() {
            return Ok(Vec::new());
        }
        // A pathspec keeps the commits touching a path equal to it or below it.
        let touching = |files: &[String]| {
            paths.is_empty()
                || files.iter().any(|f| {
                    paths.iter().any(|p| {
                        f == p
                            || f.starts_with(&if p.ends_with('/') {
                                p.clone()
                            } else {
                                format!("{p}/")
                            })
                    })
                })
        };
        Ok(self
            .commits
            .borrow()
            .iter()
            .filter(|c| touching(&c.2))
            .take(max)
            .map(|c| id(c.0))
            .collect())
    }

    fn read_window(
        &self,
        all: bool,
        max: usize,
        sink: &mut dyn FnMut(Vec<GitRevision>) -> bool,
    ) -> Result<(), String> {
        self.calls.borrow_mut().push(Call::Window { all, max });
        if *self.unborn.borrow() {
            return Err("git log exited with code 128".into());
        }
        let selected: Vec<GitRevision> = self
            .commits
            .borrow()
            .iter()
            .take(max)
            .map(|c| c.1.clone())
            .collect();
        batches(selected, sink);
        Ok(())
    }

    fn read_ids(&self, ids: &[String], sink: &mut dyn FnMut(Vec<GitRevision>) -> bool) -> Result<(), String> {
        self.calls.borrow_mut().push(Call::Ids(ids.to_vec()));
        let selected: Vec<GitRevision> = self
            .commits
            .borrow()
            .iter()
            .filter(|c| ids.contains(&id(c.0)))
            .map(|c| c.1.clone())
            .collect();
        batches(selected, sink);
        Ok(())
    }

    fn refs(&self) -> Result<Vec<GitRef>, String> {
        self.calls.borrow_mut().push(Call::Refs);
        Ok(self.refs.borrow().clone())
    }
}

pub fn git_ref(n: u64, complete: &str, name: &str, kind: RefKind, deref: bool) -> GitRef {
    GitRef {
        object_id: parse_object_id(&id(n)).unwrap(),
        complete_name: complete.to_owned(),
        name: name.to_owned(),
        kind,
        remote: String::new(),
        is_dereference: deref,
    }
}

/// A request with every toggle off; tests switch on what they exercise.
pub fn request(query: &str) -> SearchRequest {
    SearchRequest {
        query: query.to_owned(),
        scope: SearchScope::CurrentBranch,
        match_case: false,
        whole_word: false,
        semantic: false,
        limit: None,
    }
}
