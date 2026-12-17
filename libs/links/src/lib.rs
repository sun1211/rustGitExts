//! L1 library links: revision links (user-defined regex rules that turn issue ids in a commit message or branch name
//! into URLs) and avatar URL sources (GitHub noreply, GitHub email lookup, Gravatar with its MD5).
//!
//! Ported from `$SRC` `packages/core/src/features/{external-links,avatars}`. Pure: definitions in, links out.

pub mod avatar_sources;
pub mod links;
pub mod md5;
