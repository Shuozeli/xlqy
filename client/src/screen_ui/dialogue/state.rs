use bevy::prelude::Resource;

#[derive(Resource, Default)]
pub struct DialogueState {
    identity: String,
    response_pending: bool,
    pub page: usize,
    pub selected: usize,
    pub scroll: usize,
    pub input: String,
}

impl DialogueState {
    pub fn sync(&mut self, convo: &xlqy_core::Convo) {
        let identity = format!("{}:{}", convo.interaction_id, convo.node_id);
        if self.identity != identity {
            self.identity = identity;
            self.response_pending = false;
            self.page = 0;
            self.selected = 0;
            self.scroll = 0;
            self.input.clear();
        }
        self.selected = self.selected.min(convo.choices.len().saturating_sub(1));
    }

    /// Advance the source dialogue page locally. `true` means the visible
    /// page was already the final page and the caller must emit the typed
    /// server Continue response. Both the egui hit target and the declarative
    /// browser command use this exact transition.
    pub fn advance(&mut self, convo: &xlqy_core::Convo) -> bool {
        self.sync(convo);
        if self.page + 1 < convo.presentation.pages.len() {
            self.page += 1;
            false
        } else {
            convo.requires_response
        }
    }

    /// Claim the one server response allowed for the currently displayed
    /// capability. Network round trips can be slower than a double click, so
    /// the same interaction/node pair must not be submitted twice while the
    /// authoritative replacement node is still in flight.
    pub fn claim_response(&mut self, convo: &xlqy_core::Convo) -> bool {
        self.sync(convo);
        if !convo.requires_response || self.response_pending {
            return false;
        }
        self.response_pending = true;
        true
    }

    /// Whether the visible authoritative capability has already emitted its
    /// single allowed response. This is exposed only as renderer observation;
    /// callers cannot mutate or clear the capability outside `sync`.
    pub fn response_pending(&self) -> bool {
        self.response_pending
    }
}

#[cfg(test)]
mod tests {
    use super::DialogueState;

    #[test]
    fn local_pages_do_not_emit_continue_until_the_last_page() {
        let mut convo = xlqy_core::Convo::default();
        convo.interaction_id = "interaction".into();
        convo.node_id = "node".into();
        convo.requires_response = true;
        convo.presentation.pages = vec![Default::default(), Default::default(), Default::default()];
        let mut state = DialogueState::default();

        assert!(!state.advance(&convo));
        assert_eq!(state.page, 1);
        assert!(!state.advance(&convo));
        assert_eq!(state.page, 2);
        assert!(state.advance(&convo));
        assert_eq!(state.page, 2);
    }

    #[test]
    fn repeated_response_is_blocked_until_the_authoritative_node_changes() {
        // Arrange
        let mut first = xlqy_core::Convo {
            interaction_id: "interaction".into(),
            node_id: "first".into(),
            requires_response: true,
            ..Default::default()
        };
        let mut state = DialogueState::default();

        // Act
        let first_submission = state.claim_response(&first);
        let duplicate_submission = state.claim_response(&first);
        first.node_id = "second".into();
        let next_node_submission = state.claim_response(&first);

        // Assert
        assert!(first_submission);
        assert!(!duplicate_submission);
        assert!(next_node_submission);
    }
}
