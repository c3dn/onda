use crate::models::download_file_with_progress;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

const REPO_SLUG: &str = "c3dn/onda";
const RELEASES_PAGE: &str = "https://github.com/c3dn/onda/releases";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: String,
    pub download_url: Option<String>,
    pub release_page_url: String,
    pub asset_name: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    published_at: Option<String>,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

pub async fn check_for_updates() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .user_agent(format!("Onda/{}", current))
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let url = format!("https://api.github.com/repos/{}/releases/latest", REPO_SLUG);
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Update-Prüfung fehlgeschlagen: {}", e))?;

    // If no release has been published yet (HTTP 404), report up-to-date gracefully
    if resp.status().as_u16() == 404 {
        return Ok(UpdateInfo {
            current_version: current.clone(),
            latest_version: current,
            update_available: false,
            release_notes: String::new(),
            download_url: None,
            release_page_url: RELEASES_PAGE.to_string(),
            asset_name: None,
            published_at: None,
        });
    }

    if !resp.status().is_success() {
        return Err(format!("GitHub Releases HTTP {}", resp.status()));
    }

    let rel: GitHubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Ungültige Release-Antwort: {}", e))?;

    let latest = rel.tag_name.trim_start_matches('v').to_string();
    let update_available = is_newer_version(&current, &latest);
    let matched = select_platform_asset(&rel.assets);

    Ok(UpdateInfo {
        current_version: current,
        latest_version: latest,
        update_available,
        release_notes: rel.body.unwrap_or_default().trim().to_string(),
        download_url: matched.map(|a| a.browser_download_url.clone()),
        release_page_url: rel.html_url,
        asset_name: matched.map(|a| a.name.clone()),
        published_at: rel.published_at,
    })
}

pub async fn download_and_launch_update(
    app: &AppHandle,
    download_url: &str,
    asset_name: &str,
) -> Result<(), String> {
    let safe_name = std::path::Path::new(asset_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Onda-Update.exe");
    let dest = std::env::temp_dir().join("onda-updates").join(safe_name);

    download_file_with_progress(
        app,
        "app-update",
        &format!("Onda Update ({})", safe_name),
        download_url,
        &dest,
    )
    .await?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let current_exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.to_str().map(str::to_string))
            .unwrap_or_else(|| r"$env:LOCALAPPDATA\Onda\onda.exe".to_string());
        let installer_str = dest.to_string_lossy().replace('\'', "''");
        let relaunch_str = current_exe.replace('\'', "''");

        // Wait for Onda to close, run NSIS silently (/S) for true zero-click in-place upgrade, then relaunch!
        let script = format!(
            "Start-Sleep -Milliseconds 900; \
             $p = Start-Process -FilePath '{installer}' -ArgumentList '/S' -Wait -PassThru; \
             Start-Sleep -Milliseconds 500; \
             if (Test-Path '{relaunch}') {{ Start-Process -FilePath '{relaunch}' }} \
             elseif (Test-Path \"$env:LOCALAPPDATA\\Onda\\onda.exe\") {{ Start-Process -FilePath \"$env:LOCALAPPDATA\\Onda\\onda.exe\" }}",
            installer = installer_str,
            relaunch = relaunch_str
        );

        std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Silent In-Place-Update konnte nicht gestartet werden: {}", e))?;
    }

    #[cfg(target_os = "macos")]
    {
        let dmg_str = dest.to_string_lossy().replace('\'', "'\\''");
        let app_target = "/Applications/Onda.app";

        // Attempt silent in-place bundle swap in /Applications; fallback to opening the DMG cleanly
        if std::path::Path::new(app_target).exists() {
            let script = format!(
                "sleep 1; \
                 MNT=$(mktemp -d /tmp/onda-update.XXXXXX); \
                 if hdiutil attach -nobrowse -quiet -mountpoint \"$MNT\" '{dmg}'; then \
                   if [ -d \"$MNT/Onda.app\" ]; then \
                     rm -rf '{target}.old' && mv '{target}' '{target}.old' && \
                     cp -R \"$MNT/Onda.app\" '{target}' && rm -rf '{target}.old'; \
                   fi; \
                   hdiutil detach -quiet \"$MNT\" || true; \
                   rmdir \"$MNT\" 2>/dev/null || true; \
                   open '{target}'; \
                 else \
                   open '{dmg}'; \
                 fi",
                dmg = dmg_str,
                target = app_target
            );
            std::process::Command::new("sh")
                .args(["-c", &script])
                .spawn()
                .map_err(|e| format!("macOS In-Place-Update fehlgeschlagen: {}", e))?;
        } else {
            std::process::Command::new("open")
                .arg(&dest)
                .spawn()
                .map_err(|e| format!("DMG konnte nicht geöffnet werden: {}", e))?;
        }
    }

    Ok(())
}

fn select_platform_asset(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    #[cfg(target_os = "windows")]
    {
        let patterns = ["x64-setup.exe", ".exe", ".msi"];
        for pat in patterns {
            if let Some(a) = assets.iter().find(|a| a.name.to_lowercase().ends_with(pat)) {
                return Some(a);
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        let patterns = if std::env::consts::ARCH == "aarch64" {
            vec!["aarch64.dmg", "arm64.dmg", ".dmg"]
        } else {
            vec!["x64.dmg", ".dmg"]
        };
        for pat in patterns {
            if let Some(a) = assets.iter().find(|a| a.name.to_lowercase().ends_with(pat)) {
                return Some(a);
            }
        }
        None
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        assets.first()
    }
}

fn parse_semver(v: &str) -> (u64, u64, u64) {
    let clean = v.trim().trim_start_matches('v').split('-').next().unwrap_or("");
    let mut parts = clean.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn is_newer_version(current: &str, latest: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_cleanly() {
        assert!(is_newer_version("0.1.0", "0.2.0"));
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
    }
}
