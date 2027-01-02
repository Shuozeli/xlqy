//! encode.rs — Typed FlatBuffers encode/decode using C2sWrapper / S2cWrapper unions.
//!
//! Every message is wrapped in the appropriate root table so the FlatBuffers
//! union discriminates types natively — no manual tag byte on the wire.
//!
//! NOTE: FlatBufferBuilder is single-threaded and needs `&mut` access.
//! Sub-table WIPOffsets must be created BEFORE the parent table builder is opened.
//! Use explicit for-loops with push() to collect offsets without iterator closures
//! sharing `&mut fbb`.

#![allow(clippy::too_many_arguments)]

mod assistant_codec;
mod c2s_decode;
mod c2s_encode;
mod enum_maps;
mod payload_helpers;
mod s2c_decode;
mod s2c_encode;

#[cfg(test)]
mod tests;

pub(crate) use assistant_codec::assistant_stop_reason_to_gen;
pub use c2s_decode::decode_c2s;
pub use c2s_encode::{encode_c2s, encode_c2s_with_catalogue_hash};
pub(crate) use payload_helpers::build_item_slot;
pub use payload_helpers::spring_heal_fields;
pub use s2c_decode::{decode_s2c, is_world_snapshot_frame};
pub use s2c_encode::encode_s2c;
