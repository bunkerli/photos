//! Keep's share links: a link to files and folders.

use std::sync::Arc;

use bunkerli_app::shares::{NewShare, ShareItem};
use bunkerli_client::ShareMode;
use bunkerli_core::blobs::runtime;

use bunkerli_api::{described, ApiError, MadeLinkInfo, NewShareInfo, ShareTargetInfo, CancelTicket};

use crate::keep::KeepApp;

#[uniffi::export]
impl KeepApp {
    /// Makes a link to the files and folders and returns it, with the passcode if it has one.
    pub fn shared_link_create(&self, request: NewShareInfo, ticket: Arc<CancelTicket>) -> Result<MadeLinkInfo, ApiError> {
        let ShareTargetInfo::Files { items } = &request.target else { return Err(ApiError::Failed { message: "Drive links files and folders".into() }) };
        let new = NewShare {
            title: request.title.clone(),
            items: items.iter().map(|i| ShareItem { path: i.path.clone(), is_folder: i.is_folder, id: i.id.clone() }).collect(),
            mode: if request.live { ShareMode::Live } else { ShareMode::Frozen },
            allow_contributions: request.allow_contributions,
            expires_at: request.expires_ms,
            passcode: request.passcode.clone(),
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
