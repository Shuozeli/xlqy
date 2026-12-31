//! Parts of the shared screens the phone projects.

pub mod dialogue {
    pub mod assets {
        include!(concat!(env!("OUT_DIR"), "/dialogue_registry.rs"));

        /// `registry` is sorted by its lower-case source paths.
        pub(crate) fn portrait_in(registry: &[(&str, &str)], path: &str) -> Option<String> {
            let normalized = path
                .trim()
                .trim_start_matches(['/', '\\'])
                .replace('\\', "/")
                .to_lowercase();
            registry
                .binary_search_by_key(&normalized.as_str(), |(p, _)| *p)
                .ok()
                .map(|idx| crate::static_asset_url(registry[idx].1))
        }
    }

    #[derive(Default)]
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

        pub fn advance(&mut self, convo: &xlqy_core::Convo) -> bool {
            self.sync(convo);
            if self.page + 1 < convo.presentation.pages.len() {
                self.page += 1;
                false
            } else {
                convo.requires_response
            }
        }

        pub fn claim_response(&mut self, convo: &xlqy_core::Convo) -> bool {
            self.sync(convo);
            if !convo.requires_response || self.response_pending {
                return false;
            }
            self.response_pending = true;
            true
        }

        pub fn response_pending(&self) -> bool {
            self.response_pending
        }
    }
}

pub mod hud {
    pub mod location {
        pub(crate) use crate::hud_location_model_impl::HudLocation;
        pub(crate) use crate::hud_location_proj_impl::project;
    }

    pub use crate::hud_model_impl as model;
}

pub mod tasks {
    pub use crate::tasks_nav_impl as navigation;
}
