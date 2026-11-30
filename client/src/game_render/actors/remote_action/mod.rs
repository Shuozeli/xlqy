mod clips;
mod pose;
mod projection;
pub(crate) use clips::OneShotClips;
pub(crate) use pose::{apply_outcomes, pose};
pub(crate) use projection::select;

#[cfg(test)]
mod pose_tests;
#[cfg(test)]
mod tests;
