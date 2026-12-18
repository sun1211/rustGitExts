//! The real [`History`](crate::History): git through a [`GitModule`].

use gx_git_commands::commands::read::{rev_list_ids, LogOptions, RefsFilter};
use gx_git_engine::GitModule;
use gx_git_model::{GitRef, GitRevision};
use gx_search::SEARCH_BATCH_SIZE;

use crate::History;

/// Git behind the search engine.
pub struct GitHistory<'a> {
    module: &'a GitModule,
}

impl<'a> GitHistory<'a> {
    /// Reads through `module`.
    pub fn new(module: &'a GitModule) -> Self {
        Self { module }
    }

    /// One `git log` stream, read in batches until it ends or `sink` says stop.
    fn stream(
        &self,
        options: &LogOptions,
        sink: &mut dyn FnMut(Vec<GitRevision>) -> bool,
    ) -> Result<(), String> {
        let stream = self.module.open_log_stream(options).map_err(|e| e.to_string())?;
        loop {
            // 1. A batch shorter than asked for means the history ended.
            let batch = stream.read(SEARCH_BATCH_SIZE).map_err(|e| e.to_string());
            let batch = match batch {
                Ok(batch) => batch,
                Err(error) => {
                    stream.close();
                    return Err(error);
                }
            };
            let ended = batch.len() < SEARCH_BATCH_SIZE;
            if !batch.is_empty() && !sink(batch) {
                break;
            }
            if ended || stream.is_exhausted() {
                break;
            }
        }
        stream.close();
        Ok(())
    }
}

fn scope_args(all_branches: bool) -> Vec<String> {
    // `HEAD` alone fails on rev-list in some states; both forms are explicit revisions.
    vec![if all_branches { "--all" } else { "HEAD" }.to_owned()]
}

impl History for GitHistory<'_> {
    fn live_ids(&self, all_branches: bool, max: usize, paths: &[String]) -> Result<Vec<String>, String> {
        let options = LogOptions {
            extra_args: scope_args(all_branches),
            max_count: Some(max as u64),
            paths: paths.to_vec(),
            ..LogOptions::default()
        };
        // An unborn branch or an empty repository makes rev-list fail: that is "no commits", not an error.
        match self
            .module
            .execute(&rev_list_ids(&options), &gx_git_engine::ExecuteOptions::default())
        {
            Ok(result) => Ok(result.stdout_text().lines().map(str::to_owned).collect()),
            Err(_) => Ok(Vec::new()),
        }
    }

    fn read_window(
        &self,
        all_branches: bool,
        max: usize,
        sink: &mut dyn FnMut(Vec<GitRevision>) -> bool,
    ) -> Result<(), String> {
        let options = LogOptions {
            extra_args: scope_args(all_branches),
            max_count: Some(max as u64),
            ..LogOptions::default()
        };
        self.stream(&options, sink)
    }

    fn read_ids(&self, ids: &[String], sink: &mut dyn FnMut(Vec<GitRevision>) -> bool) -> Result<(), String> {
        // `--no-walk=unsorted`: just these commits, not their ancestors.
        let mut extra_args = vec!["--no-walk=unsorted".to_owned()];
        extra_args.extend(ids.iter().cloned());
        self.stream(
            &LogOptions {
                extra_args,
                ..LogOptions::default()
            },
            sink,
        )
    }

    fn refs(&self) -> Result<Vec<GitRef>, String> {
        self.module.get_refs(RefsFilter::All).map_err(|e| e.to_string())
    }
}
