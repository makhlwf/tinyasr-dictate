//! The updater: GitHub Releases, verified with this project's own minisign key.
//!
//! The repository is public, so reading the release feed needs no token and nothing here
//! holds a secret. The public key below is the one the release workflow signs with; a
//! download whose signature does not match it is never installed.
//!
//! One check runs at startup and only speaks up when there is a newer version. The menu's
//! "Check for updates" is the manual one, which also says when the app is current or when the
//! check failed.

use std::sync::Arc;

use ship_shape::{
    ui::{self, CheckTrigger},
    InstallKind, UpdateChannel, UpdaterConfig,
};
use wxdragon::prelude::WxWidget;

/// The release feed. Public repository, so this is a plain read.
pub const GITHUB_REPO: &str = "makhlwf/tinyasr-dictate";

/// The stem every release asset is named after.
pub const APP_NAME: &str = "tinyasr-dictate";

/// What the update dialogs call the app.
pub const APP_DISPLAY_NAME: &str = "tinyasr dictate";

/// The second line of the project's minisign public key (`minisign.pub`), which the release
/// workflow signs with and the app verifies with.
pub const MINISIGN_PUBLIC_KEY: &str = "RWTI6O1pNbNJROWNbPfEOqMjdQZJlK6v6V3zbWVwKi1FL08eXHYoKmnn";

/// The asset the updater looks for on this platform, which is also the name the release
/// workflow publishes. Kept in one place so a test can hold the two together.
pub fn expected_asset() -> String {
    let config = config();
    match () {
        #[cfg(target_os = "windows")]
        () => match config.install_kind {
            InstallKind::Installer => format!("{}{}_setup.exe", APP_NAME, config.asset_suffix),
            InstallKind::Portable => format!("{}{}.zip", APP_NAME, config.asset_suffix),
        },
        #[cfg(target_os = "linux")]
        () => match config.install_kind {
            InstallKind::Installer => format!("{}{}.AppImage", APP_NAME, config.asset_suffix),
            InstallKind::Portable => format!("{}{}.tar.gz", APP_NAME, config.asset_suffix),
        },
        #[cfg(target_os = "macos")]
        () => format!("{}{}.dmg", APP_NAME, config.asset_suffix),
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        () => format!("{}{}.tar.gz", APP_NAME, config.asset_suffix),
    }
}

/// What the updater is told about this build.
///
/// The version is the one compiled in, which the release workflow rewrites from the tag, so a
/// newer tag is offered and the same one is not.
pub fn config() -> UpdaterConfig {
    let mut config = UpdaterConfig::new(
        GITHUB_REPO,
        APP_NAME,
        APP_DISPLAY_NAME,
        MINISIGN_PUBLIC_KEY,
        env!("CARGO_PKG_VERSION"),
    );

    // Windows: the Inno installer, which ship-shape runs with /silent. The published names
    // carry no architecture suffix, because the one installer serves every Windows machine.
    #[cfg(target_os = "windows")]
    {
        config.install_kind = InstallKind::Installer;
    }

    // Linux: we publish a tarball per architecture, not an AppImage, so the suffix is part of
    // the name and the kind is the archive one.
    #[cfg(target_os = "linux")]
    {
        config.install_kind = InstallKind::Portable;
        config.asset_suffix = "-linux-x64".to_string();
    }

    // macOS: one disk image per architecture; the install kind is ignored there.
    #[cfg(target_os = "macos")]
    {
        config.install_kind = InstallKind::Installer;
        config.asset_suffix = "-macos-arm64".to_string();
    }

    config
}

/// Run a check. `Automatic` is the quiet startup one; `Manual` reports everything.
pub fn check(parent: &dyn WxWidget, trigger: CheckTrigger) {
    ui::run_update_check(Arc::new(config()), parent, UpdateChannel::Stable, trigger);
}

/// What happens once the window is first up: an update that relaunched us comes to the front,
/// and a quiet check runs in the background.
pub fn after_start(parent: &dyn WxWidget) {
    if ui::bring_to_front_after_update(parent) {
        crate::config::log("updater: relaunched after an update, window brought to the front");
    }
    check(parent, CheckTrigger::Automatic);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names the release workflow publishes today. If a name changes there, this fails,
    /// which is the point: a mismatch means the updater asks for a file that does not exist.
    const PUBLISHED: &[&str] = &[
        "tinyasr-dictate_setup.exe",
        "tinyasr-dictate-setup.exe",
        "tinyasr-dictate.zip",
        "tinyasr-dictate-windows-x64.zip",
        "tinyasr-dictate-linux-x64.tar.gz",
        "tinyasr-dictate-macos-arm64.tar.gz",
        "tinyasr-dictate-macos-arm64.dmg",
    ];

    #[test]
    fn the_updater_asks_for_a_file_we_publish() {
        let wanted = expected_asset();
        assert!(
            PUBLISHED.contains(&wanted.as_str()),
            "the updater asks for {wanted}, which is not one of the published files"
        );
    }

    #[test]
    fn the_repository_and_key_are_the_public_ones() {
        let config = config();
        assert_eq!(config.github_repo, "makhlwf/tinyasr-dictate");
        assert_eq!(config.current_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(config.minisign_public_key, MINISIGN_PUBLIC_KEY);
        assert!(!config.current_version.is_empty());
    }

    /// Hits the real release feed, so it is ignored by default: run it with
    /// `cargo test -- --ignored live_release_feed` when the network is available.
    #[test]
    #[ignore]
    fn live_release_feed_parses_and_decides() {
        // The running version against the real feed: either an update or "up to date", but
        // never an error, which is what a broken feed or a renamed asset looks like.
        match ship_shape::check_for_updates(&config(), UpdateChannel::Stable) {
            Ok(ship_shape::UpdateCheckOutcome::UpdateAvailable(result)) => {
                assert!(result.download_url.contains(APP_NAME));
                assert!(result.signature_url.ends_with(".minisig"));
            }
            Ok(ship_shape::UpdateCheckOutcome::UpToDate(tag)) => {
                assert!(tag.starts_with('v') || tag.chars().next().is_some_and(|c| c.is_ascii_digit()));
            }
            Err(e) => panic!("the release feed did not answer usefully: {e}"),
        }

        // A build older than everything we have shipped must be offered an update.
        let mut old = config();
        old.current_version = "0.0.1".to_string();
        match ship_shape::check_for_updates(&old, UpdateChannel::Stable) {
            Ok(ship_shape::UpdateCheckOutcome::UpdateAvailable(result)) => {
                let name = expected_asset();
                assert!(
                    result.download_url.ends_with(&name),
                    "offered {} but this platform looks for {name}",
                    result.download_url
                );
            }
            other => panic!("an old build was not offered an update: {other:?}"),
        }
    }
}
