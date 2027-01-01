//! Share links (`SharesScreen`, `ShareLinkDialog`): make a link to photos or albums, copy it,
//! update it and stop sharing.

use std::sync::Arc;

use bunkerli_app::shares::{NewShare, ShareInfo, ShareItem, ShareService};
use bunkerli_client::ShareMode;
use bunkerli_core::blobs::runtime;

use crate::{ApiError, AppKind, CancelTicket, PhotosApp, VaultCore};

/// A link as the Shared links screen lists it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct SharedLinkInfo {
    pub id: String,
    pub title: String,
    pub live: bool,
    pub member_count: u64,
    pub allows_contributions: bool,
    /// Files visitors added that are not in the vault yet.
    pub inbox_count: u64,
    pub expired: bool,
}

/// What a link opens.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum ShareTargetInfo {
    Photos { keys: Vec<String> },
    Albums { names: Vec<String> },
    /// Files and folders of Keep, by their path from the vault root.
    Files { items: Vec<SharedFileInfo> },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, uniffi::Record)]
pub struct SharedFileInfo {
    pub path: Vec<String>,
    pub is_folder: bool,
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct NewShareInfo {
    pub target: ShareTargetInfo,
    pub title: String,
    pub live: bool,
    pub allow_contributions: bool,
    pub expires_ms: Option<i64>,
    pub passcode: Option<String>,
}

/// A link that has been made.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MadeLinkInfo {
    pub url: String,
    pub passcode: Option<String>,
}


fn linked(info: &ShareInfo) -> SharedLinkInfo {
    SharedLinkInfo {
        id: info.id.clone(),
        title: info.title.clone(),
        live: info.mode == ShareMode::Live,
        member_count: info.member_count,
        allows_contributions: info.allows_contributions(),
        inbox_count: info.inbox_count,
        expired: info.expired(),
    }
}

/// What the person is told when a link cannot be made.
pub fn described(e: bunkerli_crypto::Error) -> ApiError {
    let message = match &e {
        bunkerli_crypto::Error::Cancelled => return ApiError::Cancelled,
        bunkerli_crypto::Error::Format(m) if m == bunkerli_app::shares::NOTHING_SYNCED => "Wait for your files to finish syncing, then try again.",
        bunkerli_crypto::Error::Network(_) => "No connection to the server.",
        _ => "The link could not be made.",
    };
    ApiError::Failed { message: message.into() }
}

impl VaultCore {
    pub fn shares(&self) -> ShareService {
        match self.kind {
            AppKind::Photos => ShareService::photos(self.vault_app().clone()),
            AppKind::Files => ShareService::files(self.vault_app().clone()),
        }
    }
}

#[uniffi::export]
impl VaultCore {
    /// The links as this device last listed them (no request); none before the first listing.
    pub fn known_shared_links(&self) -> Option<Vec<SharedLinkInfo>> {
        self.shares().listed().map(|all| all.iter().map(linked).collect())
    }

    pub async fn shared_links(self: Arc<Self>) -> Result<Vec<SharedLinkInfo>, ApiError> {
        crate::blocking(move || {
            let service = self.shares();
            runtime().block_on(async move { service.list().await }).map(|all| all.iter().map(linked).collect()).map_err(ApiError::from)
        })
        .await
    }

    pub async fn shared_link_url(self: Arc<Self>, id: String) -> Result<String, ApiError> {
        crate::blocking(move || {
            let service = self.shares();
            runtime()
                .block_on(async move {
                    let info = service.find(&id).await?;
                    service.link_of(&info).await
                })
                .map_err(ApiError::from)
        })
        .await
    }

    /// Takes in what visitors added, then makes the link follow the vault's confirmed state.
    pub async fn shared_link_update(self: Arc<Self>, id: String, ticket: Arc<CancelTicket>) -> Result<(), ApiError> {
        crate::blocking(move || {
            let service = self.shares();
            runtime()
                .block_on(async move {
                    let mut info = service.find(&id).await?;
                    service.adopt_contributions(&info, &ticket.cancel).await?;
                    service.publish(&mut info, &ticket.cancel).await
                })
                .map_err(ApiError::from)
        })
        .await
    }

    pub async fn shared_link_stop(self: Arc<Self>, id: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            let service = self.shares();
            runtime().block_on(async move { service.revoke(&id).await }).map_err(ApiError::from)
        })
        .await
    }
}

#[uniffi::export]
impl PhotosApp {
    /// Makes a link to the photos or albums and returns it, with the passcode if it has one.
    pub fn shared_link_create(&self, request: NewShareInfo, ticket: Arc<CancelTicket>) -> Result<MadeLinkInfo, ApiError> {
        let library = self.domain_now().library.clone();
        let items = match &request.target {
            ShareTargetInfo::Photos { keys } => keys
                .iter()
                .filter_map(|key| library.photo_by_key(key))
                .map(|photo| ShareItem { path: [library.lib.root.clone(), vec![photo.name().to_string()]].concat(), is_folder: false, id: Some(photo.key()) })
                .collect(),
            ShareTargetInfo::Albums { names } => names.iter().map(|name| ShareItem { path: library.lib.album_path(name), is_folder: true, id: None }).collect(),
            ShareTargetInfo::Files { items } => items.iter().map(|i| ShareItem { path: i.path.clone(), is_folder: i.is_folder, id: i.id.clone() }).collect(),
        };
        let new = NewShare {
            title: request.title,
            items,
            mode: if request.live { ShareMode::Live } else { ShareMode::Frozen },
            allow_contributions: request.allow_contributions,
            expires_at: request.expires_ms,
            passcode: request.passcode,
        };
        let service = self.core.shares();
        runtime()
            .block_on(async move {
                let info = service.create(new, &ticket.cancel).await?;
                Ok::<_, bunkerli_crypto::Error>(MadeLinkInfo { url: service.link_of(&info).await?, passcode: info.passcode })
            })
            .map_err(described)
    }
}
