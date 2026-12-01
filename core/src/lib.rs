//! Platform-independent download primitives for NOVA Download Manager.

mod download;
mod url_policy;

pub use download::{download_to_path, DownloadError, DownloadProgress, DownloadSummary};
pub use url_policy::{validate_download_url, UrlPolicyError};