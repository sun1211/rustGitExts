//! Message lookup: the catalogue keys features register, and the substitution of `{name}` arguments.
//! Core never joins text itself (ARCHITECTURE 7.1); this is the lookup the UI and tests use.

use std::collections::HashMap;

use gx_contracts::{Message, MessageArg};

/// The English catalogue.
#[derive(Debug, Default, Clone)]
pub struct I18n {
    strings: HashMap<String, String>,
}

impl I18n {
    pub(crate) fn add(&mut self, key: &str, text: &str) {
        self.strings.insert(key.to_owned(), text.to_owned());
    }

    /// The text of a key, or `None` when the catalogue lacks it (CI fails on a message with no key).
    pub fn lookup(&self, key: &str) -> Option<&str> {
        self.strings.get(key).map(String::as_str)
    }

    /// True when the message's key is not in the catalogue.
    pub fn is_missing(&self, message: &Message) -> bool {
        !self.strings.contains_key(&message.key)
    }

    /// The message text with every `{name}` replaced by its argument; a missing key gives the key itself.
    pub fn format(&self, message: &Message) -> String {
        let Some(template) = self.lookup(&message.key) else {
            return message.key.clone();
        };
        let mut text = template.to_owned();
        for (name, arg) in &message.args {
            let value = match arg {
                MessageArg::Text(t) => t.clone(),
                MessageArg::Number(n) => n.to_string(),
            };
            text = text.replace(&format!("{{{name}}}"), &value);
        }
        text
    }
}
