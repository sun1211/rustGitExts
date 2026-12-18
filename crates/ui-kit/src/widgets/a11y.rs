//! Test ids and mnemonic stripping shared by every widget.

use egui::{Context, Response};

/// Writes the `$SRC` `data-testid` value into the widget's AccessKit node (`author_id`).
pub fn tag(ctx: &Context, response: &Response, test_id: Option<&str>) {
    // 1. Widgets without a test id keep the default node.
    let Some(test_id) = test_id else {
        return;
    };
    // 2. Store the id on the node; kittest and the control channel look widgets up by it.
    ctx.accesskit_node_builder(response.id, |node| {
        node.set_author_id(test_id.to_owned());
    });
}

/// Names a node with an explicit label (icon-only buttons are named by their title).
pub fn name(ctx: &Context, response: &Response, label: &str) {
    ctx.accesskit_node_builder(response.id, |node| {
        node.set_label(label.to_owned());
    });
}

/// Strips the WinForms mnemonic marker (`"&Commit"` → `"Commit"`, `"&&"` → `"&"`), same as `$SRC`.
pub fn strip_mnemonic(label: &str) -> String {
    // 1. Walk the characters once; a doubled ampersand is a literal one.
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        // 2. `&&` → `&`; a lone `&` is the mnemonic marker and is dropped.
        if chars.peek() == Some(&'&') {
            chars.next();
            out.push('&');
        }
    }
    out
}
