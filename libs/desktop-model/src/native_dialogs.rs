//! Serializable descriptions of the native UI a shell can show for the UI: context menus and message sheets. The UI holds
//! the callbacks; only these plain data cross a boundary, and the shell validates them ([`sanitize_context_menu`])
//! because it never trusts the wire.

use crate::text::slice_utf16;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How an item behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NativeMenuItemType {
    Normal,
    Checkbox,
    Radio,
    Separator,
}

/// One menu entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeMenuItem {
    /// Returned when the user picks the item.
    pub id: String,
    /// The entry's own stable id (`checkout`, `copy`), when it has one: automation finds items by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub item_type: Option<NativeMenuItemType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<NativeMenuItem>>,
}

/// Deepest submenu level kept.
const MAX_DEPTH: usize = 6;
/// Most items kept in total.
const MAX_ITEMS: usize = 400;
/// Longest label or key, in UTF-16 units.
const MAX_LABEL: usize = 400;

/// Returns a clean copy of an untrusted descriptor tree, dropping anything malformed or oversized.
pub fn sanitize_context_menu(value: &Value) -> Vec<NativeMenuItem> {
    let mut remaining = MAX_ITEMS;
    sanitize_list(value, 0, &mut remaining)
}

fn sanitize_list(value: &Value, depth: usize, remaining: &mut usize) -> Vec<NativeMenuItem> {
    // 1. Not a list, or nested too deep: nothing
    let Some(items) = value.as_array().filter(|_| depth <= MAX_DEPTH) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for raw in items {
        // 2. The item budget is shared by the whole tree, so a huge tree is cut at 400 valid items
        if *remaining == 0 {
            break;
        }
        if let Some(item) = sanitize_item(raw, depth, remaining) {
            result.push(item);
        }
    }
    result
}

fn sanitize_item(raw: &Value, depth: usize, remaining: &mut usize) -> Option<NativeMenuItem> {
    // 1. An item is an object with a string id; anything else is dropped without using up budget
    let object = raw.as_object()?;
    let id = object.get("id")?.as_str()?.to_owned();
    *remaining -= 1;
    let item_type = object.get("type").and_then(Value::as_str);
    // 2. A separator keeps nothing but its id
    if item_type == Some("separator") {
        return Some(NativeMenuItem {
            id,
            key: None,
            label: None,
            enabled: None,
            checked: None,
            item_type: Some(NativeMenuItemType::Separator),
            children: None,
        });
    }
    // 3. Children are cleaned one level deeper; a present but non-list `children` becomes an empty submenu
    let children = object
        .get("children")
        .map(|children| sanitize_list(children, depth + 1, remaining));
    Some(NativeMenuItem {
        id,
        key: object
            .get("key")
            .and_then(Value::as_str)
            .map(|key| slice_utf16(key, MAX_LABEL)),
        label: Some(
            object
                .get("label")
                .and_then(Value::as_str)
                .map_or_else(String::new, |label| slice_utf16(label, MAX_LABEL)),
        ),
        // 4. Enabled unless explicitly `false`; checked only when explicitly `true`; only checkbox/radio keep a type
        enabled: Some(object.get("enabled") != Some(&Value::Bool(false))),
        checked: (object.get("checked") == Some(&Value::Bool(true))).then_some(true),
        item_type: match item_type {
            Some("checkbox") => Some(NativeMenuItemType::Checkbox),
            Some("radio") => Some(NativeMenuItemType::Radio),
            _ => None,
        },
        children,
    })
}

/// What a message sheet shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MessageSheetInput {
    /// Bold headline.
    pub title: String,
    /// Explanatory text under the headline.
    pub message: String,
    pub ok_label: String,
    pub cancel_label: Option<String>,
    /// No Cancel button (an alert).
    pub hide_cancel: bool,
    /// A destructive action: Cancel becomes the default and the action is never Enter's target.
    pub danger: bool,
    /// "Do not ask again" style checkbox.
    pub checkbox_label: Option<String>,
}

/// The icon kind of a sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageSheetType {
    Info,
    Warning,
    Question,
}

/// What the shell's message box needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSheetOptions {
    #[serde(rename = "type")]
    pub sheet_type: MessageSheetType,
    pub message: String,
    pub detail: String,
    pub buttons: Vec<String>,
    pub default_id: usize,
    pub cancel_id: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkbox_label: Option<String>,
    pub no_link: bool,
}

/// A planned sheet and which button means "confirmed".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSheetPlan {
    pub options: MessageSheetOptions,
    /// Index in `options.buttons` that means "confirmed".
    pub confirm_index: usize,
}

/// macOS puts the first button rightmost. A normal confirmation is `[OK, Cancel]` (OK default); a destructive one is
/// `[Cancel, Delete]` so Cancel is the default and the destructive button sits to its left, as the macOS guidelines ask.
pub fn plan_message_sheet(input: &MessageSheetInput) -> MessageSheetPlan {
    let cancel = input.cancel_label.clone().unwrap_or_else(|| "Cancel".to_owned());
    let options = |sheet_type, buttons: Vec<String>, default_id, cancel_id| MessageSheetOptions {
        sheet_type,
        message: input.title.clone(),
        detail: input.message.clone(),
        buttons,
        default_id,
        cancel_id,
        checkbox_label: input.checkbox_label.clone(),
        no_link: true,
    };
    // 1. An alert: one OK button
    if input.hide_cancel {
        return MessageSheetPlan {
            options: options(MessageSheetType::Info, vec![input.ok_label.clone()], 0, 0),
            confirm_index: 0,
        };
    }
    // 2. Destructive: Cancel first and default, the action second
    if input.danger {
        return MessageSheetPlan {
            options: options(
                MessageSheetType::Warning,
                vec![cancel, input.ok_label.clone()],
                0,
                0,
            ),
            confirm_index: 1,
        };
    }
    // 3. Normal: OK first and default, Cancel second
    MessageSheetPlan {
        options: options(
            MessageSheetType::Question,
            vec![input.ok_label.clone(), cancel],
            0,
            1,
        ),
        confirm_index: 0,
    }
}
