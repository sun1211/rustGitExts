//! Script trigger events (architect Appendix D). Ported: $SRC `features/scripts/events.ts`.

/// The events a script can be tied to. `Before*` events can cancel the operation; `After*` and the menu-bar entry cannot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScriptEvent {
    BeforeCommit,
    AfterCommit,
    BeforePull,
    AfterPull,
    BeforePush,
    AfterPush,
    BeforeCheckout,
    AfterCheckout,
    BeforeMerge,
    AfterMerge,
    BeforeFetch,
    AfterFetch,
    ShowInUserMenuBar,
}

impl ScriptEvent {
    /// Every event, in the order of the `$SRC` `SCRIPT_EVENTS` array.
    pub const ALL: &'static [ScriptEvent] = &[
        ScriptEvent::BeforeCommit,
        ScriptEvent::AfterCommit,
        ScriptEvent::BeforePull,
        ScriptEvent::AfterPull,
        ScriptEvent::BeforePush,
        ScriptEvent::AfterPush,
        ScriptEvent::BeforeCheckout,
        ScriptEvent::AfterCheckout,
        ScriptEvent::BeforeMerge,
        ScriptEvent::AfterMerge,
        ScriptEvent::BeforeFetch,
        ScriptEvent::AfterFetch,
        ScriptEvent::ShowInUserMenuBar,
    ];

    /// The wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            ScriptEvent::BeforeCommit => "BeforeCommit",
            ScriptEvent::AfterCommit => "AfterCommit",
            ScriptEvent::BeforePull => "BeforePull",
            ScriptEvent::AfterPull => "AfterPull",
            ScriptEvent::BeforePush => "BeforePush",
            ScriptEvent::AfterPush => "AfterPush",
            ScriptEvent::BeforeCheckout => "BeforeCheckout",
            ScriptEvent::AfterCheckout => "AfterCheckout",
            ScriptEvent::BeforeMerge => "BeforeMerge",
            ScriptEvent::AfterMerge => "AfterMerge",
            ScriptEvent::BeforeFetch => "BeforeFetch",
            ScriptEvent::AfterFetch => "AfterFetch",
            ScriptEvent::ShowInUserMenuBar => "ShowInUserMenuBar",
        }
    }

    /// The event with that wire name.
    pub fn parse(text: &str) -> Option<ScriptEvent> {
        ScriptEvent::ALL.iter().copied().find(|e| e.as_str() == text)
    }
}

/// Whether a script on `event` can cancel the operation (the six `Before*` events, `BeforeCommit` .. `BeforeFetch`).
pub fn is_cancellable_script_event(event: ScriptEvent) -> bool {
    matches!(
        event,
        ScriptEvent::BeforeCommit
            | ScriptEvent::BeforePull
            | ScriptEvent::BeforePush
            | ScriptEvent::BeforeCheckout
            | ScriptEvent::BeforeMerge
            | ScriptEvent::BeforeFetch
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Edge (P2-04): 13 events; exactly the six `Before*` ones cancel; names round-trip.
    #[test]
    fn scripts_events_13_and_only_the_before_events_cancel() {
        assert_eq!(ScriptEvent::ALL.len(), 13);
        let cancellable: Vec<&str> = ScriptEvent::ALL
            .iter()
            .filter(|e| is_cancellable_script_event(**e))
            .map(|e| e.as_str())
            .collect();
        assert_eq!(
            cancellable,
            [
                "BeforeCommit",
                "BeforePull",
                "BeforePush",
                "BeforeCheckout",
                "BeforeMerge",
                "BeforeFetch"
            ]
        );
        assert!(!is_cancellable_script_event(ScriptEvent::ShowInUserMenuBar));
        for event in ScriptEvent::ALL {
            assert_eq!(ScriptEvent::parse(event.as_str()), Some(*event));
        }
        assert_eq!(ScriptEvent::parse("beforecommit"), None);
    }
}
