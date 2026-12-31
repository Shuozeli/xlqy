//! Block pictures of the enlarged set.

use super::budget::{self, Lane};
use super::{local_content, ms_to_us, record_frame, record_static, stream, WebPackageReader};
use crate::package_assets::blocks::BlockDecoder;
use crate::package_assets::stream::stats::{FramePath, StaticLoad};
use crate::package_assets::{relative_path, AssetReference, PackageRequest, RequestError};

impl WebPackageReader {
    /// A block picture (`package_assets::blocks`): unpacked, never decoded.
    /// The desktop shell unpacks it on its own threads.
    pub(super) async fn load_blocks(
        &self,
        request: &PackageRequest<'_>,
        reference: AssetReference<'_>,
        (column, row): (u32, u32),
        started: f64,
    ) -> Result<Vec<u8>, RequestError> {
        let damaged = || RequestError::Invalid("damaged block picture".into());
        let relative = relative_path(reference)?;
        let lane = if request.is_generated() {
            Lane::Frames
        } else {
            Lane::Images
        };
        if local_content::block_frames_available() {
            // Asked for in the order in which the frames are needed.
            budget::run_in(lane, || ()).await;
            if let Some(frame) = local_content::block_frame(&relative, (column, row)).await {
                let fetched = budget::now_ms();
                let blocks = budget::run_in(lane, || frame.to_vec()).await;
                record(request, started, fetched);
                return Ok(blocks);
            }
        }
        let bytes = stream::file(&relative).await?;
        let fetched = budget::now_ms();
        let mut decoder = budget::run_in(lane, || BlockDecoder::new(&bytes, column, row))
            .await
            .ok_or_else(damaged)?;
        drop(bytes);
        while !budget::run_in(lane, || decoder.step())
            .await
            .map_err(|_| damaged())?
        {}
        record(request, started, fetched);
        Ok(decoder.finish())
    }
}

fn record(request: &PackageRequest<'_>, started: f64, fetched: f64) {
    let finished = budget::now_ms();
    if request.is_generated() {
        record_frame(FramePath::Sheet, finished - started);
    } else {
        record_static(StaticLoad {
            total_us: ms_to_us(finished - started),
            fetch_us: ms_to_us(fetched - started),
            decode_us: ms_to_us(finished - fetched),
            from_map_pack: false,
        });
    }
}
