mod assistant_resume;
mod assistant_waits;
mod event;
mod model;
mod play_mode;
mod reconnect;
mod register;
mod register_http;
mod stored_login;
mod lobby;
mod update;

pub use assistant_resume::{
    AssistantAsked, AssistantOrder, AssistantResume, AssistantResumeView,
};
pub use assistant_waits::{
    AssistantNotes, AssistantPending, AssistantWaits, StatisticsChange,
};
pub use event::*;
pub use model::*;
pub use play_mode::PlayMode;
pub use register::{RegisterField, RegisterForm, RegisterNote};
pub use register_http::*;
pub use stored_login::{StoredLogin, STORED_LOGIN_KEY};
pub use lobby::{source_legal_name_characters, DELETE_CHARACTER_NAME_MAX_BYTES};
pub use update::*;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod assistant_resume_tests;
#[cfg(test)]
mod assistant_waits_tests;
#[cfg(test)]
mod play_mode_tests;
#[cfg(test)]
mod reconnect_tests;
#[cfg(test)]
mod register_tests;
#[cfg(test)]
mod remembered_login_tests;
#[cfg(test)]
mod kicked_tests;
#[cfg(test)]
mod archetype_tests;
#[cfg(test)]
mod lobby_tests;
