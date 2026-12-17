//! L1 library `redact`: strips secrets from argv, URLs and log context before anything reaches a sink or the
//! command log view (convention §13). Ported: $SRC packages/core/src/log/{redact,index}.ts.

mod log;
mod redact;

pub use log::*;
pub use redact::*;
