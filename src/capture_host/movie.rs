use super::{MovieQuality, microphone};
/// Whether a Screenshots recording holds "While dictating": not while it
/// records the computer's sound, which that would silence, nor with no
/// microphone, when there's no voice to clear the way for.
pub(super) fn wants_quiet(system_audio: bool, microphone: &microphone::Choice) -> bool {
    !system_audio && !matches!(microphone, microphone::Choice::Silent)
}

pub(super) fn movie_for(
    clip: bool,
    screenshots: &crate::app_settings::ScreenshotSettings,
) -> MovieQuality {
    if clip {
        MovieQuality::Full(screenshots.movie_size())
    } else {
        MovieQuality::Compact
    }
}
