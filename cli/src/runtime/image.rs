//! the image check as the runtime runs it: through the backend, onto the board.

use crate::image::check::ImageCheck;

use super::backend::Backend;
use super::board::Board;

/// checks the configured image and records what the check found for `status`.
pub async fn check_image<B: Backend>(backend: &B, board: &Board, image: &str) -> ImageCheck {
    let check = backend.check_image(image).await;
    board.record_image(image, &check);
    check
}

/// records what the latest image check found of the golden macOS VM; a backend with no
/// macOS pool, or one that could not list its VMs, says nothing, so the record stays.
pub fn record_macos_golden<B: Backend>(backend: &B, board: &Board) {
    if let Some(golden) = backend.golden_macos() {
        board.record_macos_golden(golden);
    }
}

/// [`check_image`], then [`record_macos_golden`], for a check that decides whether the host
/// can start: a golden macOS VM that is missing is recorded before anything is refused.
pub async fn check_images<B: Backend>(backend: &B, board: &Board, image: &str) -> ImageCheck {
    let check = check_image(backend, board, image).await;
    if !matches!(check, ImageCheck::Unavailable(_)) {
        record_macos_golden(backend, board);
    }
    check
}
