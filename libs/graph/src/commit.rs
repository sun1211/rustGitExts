//! What the layout reads of a commit: its id, its parents and the refs that colour a branch tip.

use gx_git_model::{GitRevision, RefKind};

/// A commit as the graph sees it (a `GitRevision` converts with [`GraphCommit::from_revision`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphCommit {
    pub object_id: String,
    /// In `git log` parent order; empty for a root commit or parents not loaded yet.
    pub parent_ids: Vec<String>,
    /// Kind and short name of every ref on the commit; only branches (`Head`, `Remote`) drive a tip's colour.
    pub refs: Vec<(RefKind, String)>,
}

impl GraphCommit {
    /// A commit with an id and parents and no refs.
    pub fn new(object_id: &str, parent_ids: &[&str]) -> Self {
        Self {
            object_id: object_id.to_string(),
            parent_ids: parent_ids.iter().map(|p| (*p).to_string()).collect(),
            refs: Vec::new(),
        }
    }

    /// The same commit with one more ref.
    pub fn with_ref(mut self, kind: RefKind, name: &str) -> Self {
        self.refs.push((kind, name.to_string()));
        self
    }

    /// Reads what the graph needs from a revision.
    pub fn from_revision(revision: &GitRevision) -> Self {
        Self {
            object_id: revision.object_id.as_str().to_string(),
            parent_ids: revision
                .parent_ids
                .as_ref()
                .map(|p| p.iter().map(|id| id.as_str().to_string()).collect())
                .unwrap_or_default(),
            refs: revision.refs.iter().map(|r| (r.kind, r.name.clone())).collect(),
        }
    }
}
