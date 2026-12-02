//! Platform-independent download primitives for NOVA Download Manager.

mod download;
mod limits;
mod net;
mod resume;
mod url_policy;

pub use download::{
    download_to_path, download_to_path_cancellable, download_to_path_cancellable_with_options,
    download_to_path_with_options, DownloadError, DownloadProgress, DownloadSummary,
};
pub use limits::{check_free_space, exceeded_limit, LimitsError};
pub use net::TransferOptions;
pub use resume::{
    discard_resume_state, download_resumable, download_resumable_with_options, download_with_retry,
    download_with_retry_with_options, ResumeError, ResumeProgress, ResumeSummary, RetryPolicy,
};
pub use url_policy::{is_public_ip, validate_download_url, UrlPolicyError};
