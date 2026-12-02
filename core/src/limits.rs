//! Transfer-size policy and destination free-space checks, shared by the
//! resumable and one-shot download paths.
//!
//! Design notes:
//! - The size cap is opt-in (`TransferOptions::max_transfer_bytes` is `None`
//!   by default). A download manager must stay usable for large legitimate
//!   files; a cap is an explicit user choice, not a silent default, and
//!   there is deliberately no arbitrary small global cap.
//! - Free space is checked before any byte is written (when the server
//!   announced a total) and re-checked as bytes arrive, because the disk can
//!   fill up mid-transfer. A failed check leaves the partial data in place
//!   for the resumable path, so the user can free space and resume.

use std::path::Path;

use thiserror::Error;

/// Default bytes to keep free on the destination filesystem beyond the
/// transfer itself: a download must never fill the disk to the last byte.
pub const DEFAULT_FREE_SPACE_RESERVE_BYTES: u64 = 16 * 1024 * 1024;

/// Re-check free space after this many newly received bytes: the disk can
/// fill up mid-transfer (other apps, other downloads), so one preflight
/// check is not enough.
pub const SPACE_CHECK_INTERVAL_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum LimitsError {
    #[error("not enough free space: {needed} bytes needed, {available} bytes available")]
    InsufficientSpace { needed: u64, available: u64 },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Refuse to start (or continue) a transfer that cannot fit: `remaining` is
/// the bytes still to receive (`None` when the server never announced a
/// length); `reserve_bytes` stays free on top. Unknown lengths are only
/// checked against the reserve — the cap on received bytes is enforced by
/// the caller's stream loop via [`exceeded_limit`].
pub fn check_free_space(
    destination: &Path,
    remaining: Option<u64>,
    reserve_bytes: u64,
) -> Result<(), LimitsError> {
    let parent = destination.parent().ok_or_else(|| {
        LimitsError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "destination has no parent directory",
        ))
    })?;
    let available = fs2::available_space(parent)?;
    let needed = remaining.unwrap_or(0).saturating_add(reserve_bytes);
    if available < needed {
        return Err(LimitsError::InsufficientSpace { needed, available });
    }
    Ok(())
}

/// The configured size cap, if the transfer is already over it: `total` is
/// the server-announced total (if any), `received` the bytes already held.
/// Returns the limit that was exceeded, or `None` when the transfer is
/// within the cap (or uncapped).
pub fn exceeded_limit(total: Option<u64>, received: u64, max: Option<u64>) -> Option<u64> {
    let max = max?;
    if total.is_some_and(|t| t > max) || received > max {
        Some(max)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_space_check_refuses_impossible_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("file.bin");
        // A remaining size no disk can hold must be refused.
        let error =
            check_free_space(&dest, Some(u64::MAX), DEFAULT_FREE_SPACE_RESERVE_BYTES).unwrap_err();
        assert!(
            matches!(error, LimitsError::InsufficientSpace { .. }),
            "an impossible size must be refused, got {error:?}"
        );
        // Zero remaining (only the reserve) must pass on any normal disk.
        assert!(check_free_space(&dest, Some(0), DEFAULT_FREE_SPACE_RESERVE_BYTES).is_ok());
        // Unknown length is only checked against the reserve.
        assert!(check_free_space(&dest, None, DEFAULT_FREE_SPACE_RESERVE_BYTES).is_ok());
    }

    #[test]
    fn exceeded_limit_covers_total_and_received() {
        assert_eq!(exceeded_limit(Some(100), 0, Some(50)), Some(50));
        assert_eq!(exceeded_limit(None, 60, Some(50)), Some(50));
        assert_eq!(exceeded_limit(Some(40), 40, Some(50)), None);
        assert_eq!(exceeded_limit(Some(100), 0, None), None);
        assert_eq!(exceeded_limit(None, 0, Some(0)), None);
    }
}
