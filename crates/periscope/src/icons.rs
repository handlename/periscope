//! The app's asset source: gpui-component's icons plus the extra Lucide icons
//! the UI draws, taken from the catalog gpui-kit-assets bundles. Lucide is
//! under the ISC License; its text ships with gpui-kit-assets as
//! `LICENSE-LUCIDE`.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};
pub use gpui_kit_assets::IconName;

gpui_kit_assets::icon_assets!(
    pub ExtraIcons,
    [
        Circle,
        CircleDot,
        CircleQuestionMark,
        ClipboardCheck,
        ClipboardX,
        Code,
        CodeXml,
        Diff,
        Expand,
        EyeOff,
        FaceGrinning,
        FaceSlightlyFrowning,
        FileDiff,
        GitPullRequest,
        Image,
        Info,
        Keyboard,
        Layers,
        Link,
        ListTree,
        MessageSquare,
        MessageSquarePlus,
        PartyPopper,
        Pencil,
        Rocket,
        Trash,
        X,
    ]
);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(svg) = ExtraIcons.load(path)? {
            return Ok(Some(svg));
        }
        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit_assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
