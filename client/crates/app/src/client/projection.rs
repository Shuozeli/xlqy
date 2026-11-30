use xlqy_core::{build_view, ViewState};

use super::{ClientState, ConnectionState};

#[derive(PartialEq, Debug)]
pub struct ClientProjection {
    pub connection: ConnectionState,
    pub view: ViewState,
}

pub fn project(state: &ClientState) -> ClientProjection {
    ClientProjection {
        connection: state.connection,
        view: build_view(&state.ui, &state.world),
    }
}
