use std::io;

/// Why a new version could not be found, fetched or installed, in words for a person.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("This copy of NexMap cannot look for new versions. You can get them from the download page.")]
    NoKey,
    #[error("GitHub could not be reached. Check your connection, then try again.")]
    Offline,
    #[error("GitHub took too long to answer. Try again in a while.")]
    TooSlow,
    #[error(
        "A secure connection to GitHub could not be made. Check that this computer's clock is right, and whether your network inspects secure connections."
    )]
    NotSecure,
    #[error("The connection was lost. Try again, and the download carries on from there.")]
    CutOff,
    #[error("There is nothing about new versions on GitHub at the moment. Try again later.")]
    Missing,
    #[error("GitHub could not answer just now (error {0}). Try again in a while.")]
    Refused(u16),
    #[error("GitHub sent NexMap on to {0}, which is not one of its own addresses, so it stopped there.")]
    Elsewhere(String),
    #[error("GitHub sent far more than was expected, so NexMap stopped reading.")]
    TooLarge,
    #[error(
        "What GitHub sent is not signed by NexMap's authors, so it was not used. Try again later, or look at the download page."
    )]
    NotSigned,
    #[error("This version is too old to update itself to the newest one. Get it from the download page.")]
    TooOld,
    #[error("What GitHub sent about the new version cannot be read: {0}.")]
    Unreadable(String),
    #[error("Version {0} is not newer than the one you have.")]
    NotNewer(String),
    #[error("The new version has no file for this computer. The download page lists what there is.")]
    NoFile,
    #[error("The new version needs {0} or newer.")]
    NeedsSystem(String),
    #[error("The download was damaged on the way, so it was thrown away. Try again.")]
    Damaged,
    #[error("The disk is full. Make some room, then try again.")]
    DiskFull,
    #[error("NexMap could not {action}. {source}")]
    Disk { action: &'static str, source: io::Error },
    #[error("Stopped.")]
    Stopped,
    #[error("The new version does not start on this computer, so NexMap kept the one you have.")]
    DoesNotStart,
    #[error("The installation was not allowed, so nothing was changed.")]
    NotAllowed,
    #[error("Another program is installing software at the moment. Wait until it is done, then try again.")]
    Busy,
    #[error(
        "The new version is installed, but does not start on this computer. The download page has the one you had."
    )]
    PackageDoesNotStart,
    #[error("The system could not install the new version. {0}")]
    InstallFailed(String),
}

impl Error {
    /// Wraps a failure to read or write, telling a full disk from the rest.
    pub(crate) fn disk(action: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |source| match source.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::DiskFull,
            _ => Self::Disk { action, source },
        }
    }

    /// Whether the download page is a better way on than trying again.
    pub fn wants_page(&self) -> bool {
        matches!(
            self,
            Self::NoKey
                | Self::NotSigned
                | Self::TooOld
                | Self::Unreadable(_)
                | Self::NoFile
                | Self::DoesNotStart
                | Self::PackageDoesNotStart
                | Self::InstallFailed(_)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_called_that() {
        let told = |kind: io::ErrorKind| Error::disk("save the download")(kind.into());
        assert!(matches!(told(io::ErrorKind::StorageFull), Error::DiskFull));
        assert!(
            told(io::ErrorKind::PermissionDenied)
                .to_string()
                .starts_with("NexMap could not save the download. ")
        );
    }
}
