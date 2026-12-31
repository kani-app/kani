//! Application-layer error type — no Axum dependency.

pub type Result<T, E = ServiceError> = std::result::Result<T, E>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceState {
    Removed,
    Off,
    NotLoaded,
}

impl SourceState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Removed => "source_removed",
            Self::Off => "source_off",
            Self::NotLoaded => "source_not_loaded",
        }
    }

    fn explained(self) -> &'static str {
        match self {
            Self::Removed => "is no longer installed",
            Self::Off => "is switched off",
            Self::NotLoaded => "could not be loaded",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Source {0} is disabled")]
    SourceDisabled(i64),

    #[error("{name} {}", state.explained())]
    SourceUnavailable { name: String, state: SourceState },

    #[error("The source no longer lists any chapters for this series")]
    NoChaptersListed,

    #[error("The page loaded, but nothing on it matched")]
    NothingMatched(String),

    #[error("Conflict: {0}")]
    Conflict(String),

    #[error("Permission denied: {0}")]
    Forbidden(String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Rate limited")]
    RateLimited { retry_after_secs: Option<u64> },

    /// The tracker rejected our credentials (401/403, or a refusal to refresh).
    /// Distinct from `Internal` because the caller must flag the link for
    /// re-authentication rather than retry it.
    #[error("Tracker authentication expired: {0}")]
    TrackerAuthExpired(String),

    #[error(
        "'{source_name}' comes from a different author than the installed source. \
         Confirm the change to replace it."
    )]
    AuthorChanged {
        source_name: String,
        current: Option<String>,
        offered: String,
    },

    #[error("Possible duplicate")]
    PossibleDuplicate(Vec<crate::service::dedup::SimilarMangaHit>),

    #[error("{title} is in the trash")]
    InTrash { manga_id: i64, title: String },

    #[error(transparent)]
    Core(#[from] kani_core::Error),

    #[error(transparent)]
    Db(#[from] sqlx::Error),

    #[error(transparent)]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    TryFromInt(#[from] std::num::TryFromIntError),

    #[error(transparent)]
    RequestError(#[from] rquest::Error),
}

pub(crate) struct SourceFailure {
    pub kind: String,
    pub message: Option<String>,
    pub address: Option<String>,
}

impl SourceFailure {
    pub fn message_for_everyone(self) -> Option<String> {
        self.message
            .filter(|_| !matches!(self.kind.as_str(), "internal" | "unknown"))
    }
}

impl ServiceError {
    pub(crate) fn source_failure(&self) -> SourceFailure {
        match self {
            Self::NothingMatched(_) | Self::NoChaptersListed => SourceFailure {
                kind: "empty".into(),
                message: None,
                address: None,
            },
            Self::Core(kani_core::Error::Extension(e)) => SourceFailure {
                kind: e.kind.to_string(),
                message: Some(e.message.clone()),
                address: e.source_url.clone(),
            },
            other => SourceFailure {
                kind: "internal".into(),
                message: Some(other.to_string()),
                address: None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kani_shared::extension::ExtensionError;

    #[test]
    fn everyone_reads_what_the_site_answered_but_not_what_broke_inside() {
        let answered = ServiceError::Core(kani_core::Error::Extension(ExtensionError::network(
            "HTTP 500".into(),
        )));
        assert_eq!(
            answered.source_failure().message_for_everyone().as_deref(),
            Some("HTTP 500")
        );
        for inside in [
            ServiceError::Internal("no such table: manga".into()),
            ServiceError::Core(kani_core::Error::Extension(ExtensionError::internal(
                "panicked at lib.rs".into(),
            ))),
        ] {
            assert!(inside.source_failure().message.is_some());
            assert_eq!(inside.source_failure().message_for_everyone(), None);
        }
    }
}
