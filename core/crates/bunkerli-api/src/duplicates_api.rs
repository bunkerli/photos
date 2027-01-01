//! The Duplicates screen (`DuplicatesScreen`): the groups of identical, likely duplicate and
//! similar photos of the current library, and the scan behind them.

use std::sync::Arc;

use bunkerli_photos::duplicate_merge::{MergeField, MergeOutcome};
use bunkerli_photos::duplicates::{DuplicateCluster, DuplicatesController, KindTotals};
use bunkerli_photos::file_header::PhotoFormat;
use bunkerli_photos::image_compare::Picture;
use bunkerli_photos::keeper_verdict::{Basis, Finding, FindingKind, Mark, VerdictKind};

use crate::{ApiError, LibraryListener, PhotosApp, PhotoInfo};

/// One photo of a group with what the index knows of its original.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicateMemberInfo {
    pub photo: PhotoInfo,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// How the original is stored, once the start of it has been read.
    pub format: Option<DuplicatePhotoFormat>,
    /// What favours the photo kept over this one (none for the photo kept, or when they tie).
    pub findings: Vec<DuplicateFindingInfo>,
    /// How this copy was made, where that explains it losing.
    pub marks: Vec<DuplicateMark>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DuplicatePhotoFormat {
    Raw,
    Heic,
    Avif,
    Jpeg,
    Png,
    Webp,
    Gif,
    Tiff,
    Other,
}

impl From<PhotoFormat> for DuplicatePhotoFormat {
    fn from(f: PhotoFormat) -> Self {
        match f {
            PhotoFormat::Raw => DuplicatePhotoFormat::Raw,
            PhotoFormat::Heic => DuplicatePhotoFormat::Heic,
            PhotoFormat::Avif => DuplicatePhotoFormat::Avif,
            PhotoFormat::Jpeg => DuplicatePhotoFormat::Jpeg,
            PhotoFormat::Png => DuplicatePhotoFormat::Png,
            PhotoFormat::Webp => DuplicatePhotoFormat::Webp,
            PhotoFormat::Gif => DuplicatePhotoFormat::Gif,
            PhotoFormat::Tiff => DuplicatePhotoFormat::Tiff,
            PhotoFormat::Other => DuplicatePhotoFormat::Other,
        }
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicateGroupInfo {
    pub key: String,
    /// "exact", "duplicates" or "similar".
    pub kind: String,
    /// Best first.
    pub members: Vec<DuplicateMemberInfo>,
    pub verdict: DuplicateVerdictKind,
    /// What favours the first photo, strongest first.
    pub keeper_findings: Vec<DuplicateFindingInfo>,
    /// Some finding is only read from the headers, for want of measuring the originals.
    pub unchecked: bool,
    /// What keeping the first and deleting the others frees (0 for similar photos, stacked).
    pub freed_bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct DuplicateKindTotals {
    pub groups: u64,
    pub bytes: u64,
}

impl From<KindTotals> for DuplicateKindTotals {
    fn from(t: KindTotals) -> Self {
        DuplicateKindTotals { groups: t.groups as u64, bytes: t.bytes }
    }
}

/// The screen's header: the groups of each kind, what merging them frees, and the photos still
/// to be checked.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct DuplicatesTotalsInfo {
    pub exact: DuplicateKindTotals,
    pub duplicates: DuplicateKindTotals,
    pub similar: DuplicateKindTotals,
    pub groups: u64,
    pub bytes: u64,
    pub backlog: u64,
}

/// How sure the core is that the first photo of a group is the one to keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DuplicateVerdictKind {
    Clear,
    /// One copy has more pixels and another is cleaner: the choice is the user's.
    Mixed,
    NoClearBest,
}

impl From<VerdictKind> for DuplicateVerdictKind {
    fn from(k: VerdictKind) -> Self {
        match k {
            VerdictKind::Clear => DuplicateVerdictKind::Clear,
            VerdictKind::Mixed => DuplicateVerdictKind::Mixed,
            VerdictKind::NoClearBest => DuplicateVerdictKind::NoClearBest,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DuplicateFindingKind {
    LessCompressed,
    DetailConfirmed,
    MorePixels,
    NoExtraDetail,
    WorseEncode,
    LiveClip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DuplicateBasis {
    Measured,
    Header,
    Unchecked,
}

/// One test's result: which way it points (the kept photo's side) and how it was arrived at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct DuplicateFindingInfo {
    pub kind: DuplicateFindingKind,
    pub basis: DuplicateBasis,
}

impl From<Finding> for DuplicateFindingInfo {
    fn from(f: Finding) -> Self {
        DuplicateFindingInfo {
            kind: match f.kind {
                FindingKind::LessCompressed => DuplicateFindingKind::LessCompressed,
                FindingKind::DetailConfirmed => DuplicateFindingKind::DetailConfirmed,
                FindingKind::MorePixels => DuplicateFindingKind::MorePixels,
                FindingKind::NoExtraDetail => DuplicateFindingKind::NoExtraDetail,
                FindingKind::WorseEncode => DuplicateFindingKind::WorseEncode,
                FindingKind::LiveClip => DuplicateFindingKind::LiveClip,
            },
            basis: match f.basis {
                Basis::Measured => DuplicateBasis::Measured,
                Basis::Header => DuplicateBasis::Header,
                Basis::Unchecked => DuplicateBasis::Unchecked,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DuplicateMark {
    Messaging,
    Editor,
    NoCameraData,
    ExtensionMismatch,
}

impl From<Mark> for DuplicateMark {
    fn from(m: Mark) -> Self {
        match m {
            Mark::Messaging => DuplicateMark::Messaging,
            Mark::Editor => DuplicateMark::Editor,
            Mark::NoCameraData => DuplicateMark::NoCameraData,
            Mark::ExtensionMismatch => DuplicateMark::ExtensionMismatch,
        }
    }
}

/// One photo of a group decoded by the platform for measuring: its photo key and its RGBA
/// pixels, orientation applied.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicatePicture {
    pub key: String,
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicateMeasuredInfo {
    /// The group judged again with the measures (its key may have changed); none if it is gone.
    pub group: Option<DuplicateGroupInfo>,
}

/// A kind of metadata a merge gives the photo kept (the screen words it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DuplicateMergeField {
    Date,
    Location,
    Caption,
    Keywords,
    People,
    Camera,
    Rating,
    OriginalName,
    Stack,
}

impl From<MergeField> for DuplicateMergeField {
    fn from(f: MergeField) -> Self {
        match f {
            MergeField::Date => DuplicateMergeField::Date,
            MergeField::Location => DuplicateMergeField::Location,
            MergeField::Caption => DuplicateMergeField::Caption,
            MergeField::Keywords => DuplicateMergeField::Keywords,
            MergeField::People => DuplicateMergeField::People,
            MergeField::Camera => DuplicateMergeField::Camera,
            MergeField::Rating => DuplicateMergeField::Rating,
            MergeField::OriginalName => DuplicateMergeField::OriginalName,
            MergeField::Stack => DuplicateMergeField::Stack,
        }
    }
}

/// What merging a group would give the photo kept, and how many copies it deletes.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicateMergePreview {
    /// The albums it would be put in.
    pub albums: Vec<String>,
    pub favorite: bool,
    pub live_clip: bool,
    /// People its faces or attributions would gain.
    pub people: u64,
    pub fields: Vec<DuplicateMergeField>,
    pub deleted: u64,
}

/// A group to merge and the photo (its key) to keep.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicateMergeChoice {
    pub key: String,
    pub keeper: String,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicateMergeFailure {
    pub key: String,
    pub message: String,
}

/// What a merge did: the groups merged (one version), those that could not be, and the token
/// `duplicate_merge_undo` takes to put the merged ones back.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicateMergeOutcome {
    pub merged: Vec<String>,
    pub failed: Vec<DuplicateMergeFailure>,
    pub undo: Option<String>,
}

impl From<MergeOutcome> for DuplicateMergeOutcome {
    fn from(o: MergeOutcome) -> Self {
        DuplicateMergeOutcome {
            merged: o.merged,
            failed: o.failed.into_iter().map(|(key, message)| DuplicateMergeFailure { key, message }).collect(),
            undo: o.undo,
        }
    }
}

fn changed_group() -> ApiError {
    ApiError::Failed { message: "that group has changed".into() }
}

fn failed(e: impl std::fmt::Display) -> ApiError {
    ApiError::Failed { message: e.to_string() }
}

/// Where the duplicates scan stands, for the screen's notice.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DuplicatesStatusInfo {
    pub loaded: bool,
    pub refreshing: bool,
    pub running: bool,
    pub forced: bool,
    pub held_reason: Option<String>,
    pub progress_done: Option<u64>,
    pub progress_total: Option<u64>,
    pub error: Option<String>,
}

impl PhotosApp {
    /// `duplicate_merge_many`'s work, on the calling thread.
    pub(crate) fn duplicate_merge_many_now(&self, choices: Vec<DuplicateMergeChoice>) -> Result<DuplicateMergeOutcome, ApiError> {
        let controller = self.duplicates_controller();
        let editor = self.domain_now().editor.clone();
        let mut bundles = Vec::new();
        let mut unread = Vec::new();
        for choice in choices {
            let prepared = controller.cluster(&choice.key).ok_or_else(changed_group).and_then(|c| editor.prepare_merge(&c, &choice.keeper).map_err(failed));
            match prepared {
                Ok(b) => bundles.push(b),
                Err(e) => unread.push(DuplicateMergeFailure { key: choice.key, message: e.to_string() }),
            }
        }
        let mut outcome: DuplicateMergeOutcome = editor.merge_duplicates(bundles, &self.duplicates.merges).map_err(failed)?.into();
        outcome.failed.splice(0..0, unread);
        self.duplicates.poke();
        Ok(outcome)
    }

    fn duplicates_controller(&self) -> Arc<DuplicatesController> {
        self.duplicates.controller_for(&self.domain_now().library.lib)
    }

    fn group_info(&self, cluster: &DuplicateCluster) -> DuplicateGroupInfo {
        let photos: Vec<_> = cluster.members.iter().map(|m| m.photo.clone()).collect();
        let infos = self.infos_of(&photos);
        DuplicateGroupInfo {
            key: cluster.key(),
            kind: cluster.kind.name().into(),
            members: cluster
                .members
                .iter()
                .zip(infos)
                .map(|(m, photo)| {
                    let lost = cluster.verdict.lost_of(&m.record.id);
                    DuplicateMemberInfo {
                        photo,
                        width: m.record.width.map(|w| w as u32),
                        height: m.record.height.map(|h| h as u32),
                        format: m.record.format.map(Into::into),
                        findings: lost.map(|l| l.findings.iter().copied().map(Into::into).collect()).unwrap_or_default(),
                        marks: lost.map(|l| l.marks.iter().copied().map(Into::into).collect()).unwrap_or_default(),
                    }
                })
                .collect(),
            verdict: cluster.verdict.kind.into(),
            keeper_findings: cluster.verdict.keeper_findings.iter().copied().map(Into::into).collect(),
            unchecked: cluster.verdict.unchecked(),
            freed_bytes: cluster.freed_bytes(),
        }
    }
}

#[uniffi::export]
impl PhotosApp {
    /// Follows the current library's duplicates while a screen shows them: calls `listener` when
    /// the groups or the scan change. Pair with `unwatch_duplicates`.
    pub fn watch_duplicates(&self, listener: Arc<dyn LibraryListener>) {
        let controller = self.duplicates_controller();
        controller.attach(&self.domain_now().library);
        let (a, b) = (listener.clone(), listener);
        let mut watch = self.duplicates_watch.lock().unwrap();
        if !watch.is_empty() {
            controller.detach();
        }
        *watch = vec![controller.listen(Arc::new(move || a.changed())), self.duplicates.listen(Arc::new(move || b.changed()))];
    }

    /// One watch at a time: a second `watch_duplicates` takes the slot, and this ends whichever holds it.
    pub fn unwatch_duplicates(&self) {
        let mut watch = self.duplicates_watch.lock().unwrap();
        if watch.is_empty() {
            return;
        }
        watch.clear();
        self.duplicates_controller().detach();
    }

    /// Reads the index and regroups (slow: call off the main thread).
    pub async fn duplicates_refresh(self: Arc<Self>) -> Result<(), ApiError> {
        crate::blocking(move || {
            let controller = self.duplicates_controller();
            let library = self.domain_now().library.clone();
            let _ = library.reload();
            bunkerli_core::blobs::runtime().block_on(controller.refresh(None));
            self.duplicates.poke();
            Ok(())
        })
        .await
    }

    pub async fn duplicates_status(self: Arc<Self>) -> DuplicatesStatusInfo {
        crate::blocking(move || {
            let controller = self.duplicates_controller();
            let progress = self.duplicates.progress_for(&controller);
            DuplicatesStatusInfo {
                loaded: controller.loaded(),
                refreshing: controller.refreshing(),
                running: self.duplicates.running(),
                forced: self.duplicates.forced(),
                held_reason: self.duplicates.held_reason().or_else(|| self.duplicates.blocked_reason()),
                progress_done: progress.map(|p| p.done as u64),
                progress_total: progress.map(|p| p.total as u64),
                error: controller.error(),
            }
        })
        .await
    }

    /// How many photos of the current library wait to be hashed or compared (O(photos): off the
    /// main thread).
    pub fn duplicates_backlog(&self) -> u64 {
        self.duplicates_controller().backlog() as u64
    }

    /// The header's numbers: groups and bytes of each kind, and the backlog (O(photos): off the
    /// main thread).
    pub async fn duplicates_totals(self: Arc<Self>) -> DuplicatesTotalsInfo {
        crate::blocking(move || {
            let controller = self.duplicates_controller();
            let t = controller.totals();
            DuplicatesTotalsInfo {
                exact: t.exact.into(),
                duplicates: t.duplicates.into(),
                similar: t.similar.into(),
                groups: t.groups() as u64,
                bytes: t.bytes(),
                backlog: controller.backlog() as u64,
            }
        })
        .await
    }

    /// The groups to show: exact duplicates, then likely duplicates, then similar photos.
    pub async fn duplicate_groups(self: Arc<Self>) -> Vec<DuplicateGroupInfo> {
        crate::blocking(move || {
            let controller = self.duplicates_controller();
            [controller.exact(), controller.duplicates(), controller.similar()].iter().flat_map(|clusters| clusters.iter().map(|c| self.group_info(c)).collect::<Vec<_>>()).collect()
        })
        .await
    }

    /// Says the photos of the group are not duplicates of one another (a similar group stops being
    /// offered at all).
    pub async fn duplicate_keep_apart(self: Arc<Self>, key: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            let controller = self.duplicates_controller();
            let cluster = controller.cluster(&key).ok_or(ApiError::Failed { message: "that group has changed".into() })?;
            bunkerli_core::blobs::runtime().block_on(controller.keep_apart(&cluster)).map_err(|message| ApiError::Failed { message })
        })
        .await
    }

    /// Measures the pixels of the group's photos for its review (all of them, so they rank by it)
    /// and ranks the group again: compression blocks and real detail decide before pixel counts.
    /// Slow: call off the main thread.
    pub async fn duplicate_measure_pixels(self: Arc<Self>, key: String, pictures: Vec<DuplicatePicture>) -> Result<DuplicateMeasuredInfo, ApiError> {
        crate::blocking(move || {
            let controller = self.duplicates_controller();
            let cluster = controller.cluster(&key).ok_or(ApiError::Failed { message: "that group has changed".into() })?;
            let mut decoded = Vec::new();
            for p in pictures {
                if p.width == 0 || p.height == 0 || p.rgba.len() != p.width as usize * p.height as usize * 4 {
                    return Err(ApiError::Failed { message: "the picture's pixels do not match its size".into() });
                }
                decoded.push((p.key, Picture { rgba: p.rgba, width: p.width as usize, height: p.height as usize, file_bytes: 0, jpeg_quality: None }));
            }
            let now = bunkerli_core::blobs::runtime().block_on(controller.measure(&cluster, decoded)).map_err(|message| ApiError::Failed { message })?;
            Ok(DuplicateMeasuredInfo { group: now.map(|c| self.group_info(&c)) })
        })
        .await
    }

    /// What merging the group `key` into the photo `keeper` would add to it (reads the copies'
    /// sidecars: slow, call off the main thread).
    pub async fn duplicate_merge_preview(self: Arc<Self>, key: String, keeper: String) -> Result<DuplicateMergePreview, ApiError> {
        crate::blocking(move || {
            let cluster = self.duplicates_controller().cluster(&key).ok_or_else(changed_group)?;
            let editor = self.domain_now().editor.clone();
            let bundle = editor.prepare_merge(&cluster, &keeper).map_err(failed)?;
            let a = bundle.adds.clone();
            editor.discard_merge(bundle);
            Ok(DuplicateMergePreview {
                albums: a.albums,
                favorite: a.favorite,
                live_clip: a.live_clip,
                people: a.people as u64,
                fields: a.fields.into_iter().map(Into::into).collect(),
                deleted: a.deleted as u64,
            })
        })
        .await
    }

    /// Merges the group `key` into the photo `keeper` and deletes the other copies (to Lost &
    /// found), as one bundle in one commit. Exact and likely duplicates only. Slow: call off the
    /// main thread; the group leaves the screen as soon as its changes are on this device.
    pub async fn duplicate_merge(self: Arc<Self>, key: String, keeper: String) -> Result<DuplicateMergeOutcome, ApiError> {
        crate::blocking(move || {
            let outcome = self.duplicate_merge_many_now(vec![DuplicateMergeChoice { key, keeper }])?;
            match outcome.failed.first() {
                Some(f) => Err(ApiError::Failed { message: f.message.clone() }),
                None => Ok(outcome),
            }
        })
        .await
    }

    /// Merges several groups as one upload batch: every group's merge and deletes are added as
    /// pending changes, so all of them leave the screen at once, and the batch is committed once
    /// (one version). A group that cannot be read now, or whose bundle fails, is left as it was and
    /// listed in `failed`; the others go on.
    pub async fn duplicate_merge_many(self: Arc<Self>, choices: Vec<DuplicateMergeChoice>) -> Result<DuplicateMergeOutcome, ApiError> {
        crate::blocking(move || {
            self.duplicate_merge_many_now(choices)
        })
        .await
    }

    /// Puts back what the merge with `token` did, as one commit. Returns how many groups came back.
    pub async fn duplicate_merge_undo(self: Arc<Self>, token: String) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let editor = self.domain_now().editor.clone();
            let n = editor.undo_merge(&token, &self.duplicates.merges).map_err(failed)?;
            self.duplicates.poke();
            Ok(n as u64)
        })
        .await
    }

    pub async fn duplicates_poke(self: Arc<Self>) {
        crate::blocking(move || {
            self.duplicates.poke();
        })
        .await
    }

    pub fn duplicates_run_now(&self) {
        self.duplicates.run_now();
    }

    pub fn duplicates_stop(&self) {
        self.duplicates.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_marks_and_verdicts_cross_the_api_as_they_are() {
        let f: DuplicateFindingInfo = Finding { kind: FindingKind::DetailConfirmed, basis: Basis::Unchecked }.into();
        assert_eq!((f.kind, f.basis), (DuplicateFindingKind::DetailConfirmed, DuplicateBasis::Unchecked));
        for (kind, api) in [
            (FindingKind::LessCompressed, DuplicateFindingKind::LessCompressed),
            (FindingKind::MorePixels, DuplicateFindingKind::MorePixels),
            (FindingKind::NoExtraDetail, DuplicateFindingKind::NoExtraDetail),
            (FindingKind::WorseEncode, DuplicateFindingKind::WorseEncode),
            (FindingKind::LiveClip, DuplicateFindingKind::LiveClip),
        ] {
            assert_eq!(DuplicateFindingInfo::from(Finding { kind, basis: Basis::Measured }).kind, api);
        }
        assert_eq!(DuplicateMark::from(Mark::ExtensionMismatch), DuplicateMark::ExtensionMismatch);
        assert_eq!(DuplicateMark::from(Mark::NoCameraData), DuplicateMark::NoCameraData);
        assert_eq!(DuplicateVerdictKind::from(VerdictKind::Mixed), DuplicateVerdictKind::Mixed);
        assert_eq!(DuplicateVerdictKind::from(VerdictKind::NoClearBest), DuplicateVerdictKind::NoClearBest);
    }
}
