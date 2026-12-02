//! Platform-independent download primitives for NOVA Download Manager.

mod download;
mod resume;
mod url_policy;

pub use download::{
    download_to_path, download_to_path_cancellable, DownloadError, DownloadProgress,
    DownloadSummary,
};
pub use resume::{
    download_resumable, download_with_retry, ResumeError, ResumeProgress, ResumeSummary,
    RetryPolicy,
};
pub use url_policy::{validate_download_url, UrlPolicyError};
