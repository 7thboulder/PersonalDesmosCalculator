//! Updating the app from GitHub. Every merge to main publishes a release
//! named `build-N` holding the new graphcalc.exe and graphcalc-macos.zip,
//! and every open pull request keeps a pre-release named `pr-N` with its
//! latest builds (see .github/workflows/windows.yml). The app reads the
//! releases, downloads its own platform's file (Windows takes only the .exe,
//! a Mac only the -macos.zip, so neither can install the other's) and swaps
//! it in beside itself. A running program can be renamed on both, so the
//! old one becomes `<name>.old.exe` or `<Name>.old.app` (kept to go back
//! to) and the new one takes its name, ready for the next start.

#![cfg_attr(not(gui), allow(dead_code))]

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const REPO: &str = "7thboulder/PersonalDesmosCalculator";

/// The CI run that built this exe, shared by main and pull request builds
/// so later builds always have bigger numbers. None for a local build.
pub fn build() -> Option<u64> {
    option_env!("GRAPHCALC_BUILD").and_then(|b| b.trim().parse().ok())
}

/// `main`, or `pr-66` for a pull request's build. None for a local build.
pub fn channel() -> Option<&'static str> {
    option_env!("GRAPHCALC_CHANNEL").filter(|c| !c.is_empty())
}

/// What the menu calls this exe: "Build 412", "Build 415 (PR #66)" or
/// "Local build".
pub fn label() -> String {
    describe(build(), channel())
}

fn describe(build: Option<u64>, channel: Option<&str>) -> String {
    match (build, channel.and_then(|c| c.strip_prefix("pr-"))) {
        (Some(b), Some(pr)) => format!("Build {b} (PR #{pr})"),
        (Some(b), None) => format!("Build {b}"),
        (None, _) => "Local build".into(),
    }
}

/// Which kind of build a release file is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Platform {
    Windows,
    Mac,
}

/// The Mac build's file in each release: the zipped .app.
pub const MAC_ASSET: &str = "graphcalc-macos.zip";

impl Platform {
    /// The platform this app was built for.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else {
            Platform::Windows
        }
    }

    /// Whether a release file with this name is a build for this platform.
    /// Windows builds have always taken only an .exe, so they never pick
    /// up the Mac zip.
    pub fn wants(self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        match self {
            Platform::Windows => name.ends_with(".exe"),
            Platform::Mac => name.ends_with("-macos.zip"),
        }
    }
}

/// One downloadable build.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub build: u64,
    /// The pull request a pre-release was built from.
    pub pr: Option<u64>,
    pub title: String,
    /// What changed: merged pull requests for a main build, the pull
    /// request's commits for a PR build.
    pub changes: Vec<String>,
    /// The download for this platform (an .exe, or the Mac's zipped app).
    pub exe: String,
    pub published: String,
}

impl Release {
    pub fn label(&self) -> String {
        describe(
            Some(self.build),
            self.pr.map(|p| format!("pr-{p}")).as_deref(),
        )
    }

    fn to_json(&self) -> Value {
        json!({
            "build": self.build,
            "pr": self.pr,
            "title": self.title,
            "label": self.label(),
            "changes": self.changes,
            "exe": self.exe,
            "published": self.published,
        })
    }
}

/// The builds in GitHub's list of releases, newest first. Releases with no
/// file for this platform or no build number are left out.
pub fn parse_releases(list: &Value) -> Vec<Release> {
    parse_releases_for(list, Platform::current())
}

pub fn parse_releases_for(list: &Value, platform: Platform) -> Vec<Release> {
    let mut out: Vec<Release> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"] != true)
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            let body = r["body"].as_str().unwrap_or("");
            let pr = tag.strip_prefix("pr-").and_then(|n| n.parse().ok());
            let build = marked_build(body)
                .or_else(|| tag.strip_prefix("build-").and_then(|n| n.parse().ok()))?;
            let exe = r["assets"]
                .as_array()?
                .iter()
                .find(|a| a["name"].as_str().is_some_and(|n| platform.wants(n)))?
                ["browser_download_url"]
                .as_str()?
                .to_owned();
            Some(Release {
                build,
                pr,
                title: r["name"].as_str().unwrap_or(tag).to_owned(),
                changes: changes(body),
                exe,
                published: r["published_at"].as_str().unwrap_or("").to_owned(),
            })
        })
        .collect();
    out.sort_by_key(|r| std::cmp::Reverse(r.build));
    out
}

/// `<!-- build 412 -->`, which CI puts at the top of each release's notes.
fn marked_build(body: &str) -> Option<u64> {
    let start = body.find("<!-- build ")? + "<!-- build ".len();
    let rest = &body[start..];
    rest[..rest.find("-->")?].trim().parse().ok()
}

/// The bullet points of a release's notes, without GitHub's "by @someone
/// in https://…" at the end of each generated one.
fn changes(body: &str) -> Vec<String> {
    body.lines()
        .filter_map(|l| {
            let l = l.trim();
            let item = l.strip_prefix("* ").or_else(|| l.strip_prefix("- "))?;
            let item = match item.rfind(" by @") {
                Some(i) if item[i..].contains(" in https://") => &item[..i],
                _ => item,
            };
            let item = item.trim();
            (!item.is_empty()).then(|| item.to_owned())
        })
        .collect()
}

/// What a check found, for the menu: the newest main build and everything
/// that changed since this one, and the open pull requests' builds.
pub fn summarize(releases: &[Release], current: Option<u64>) -> Value {
    let main: Vec<&Release> = releases.iter().filter(|r| r.pr.is_none()).collect();
    let newer: Vec<&Release> = main
        .iter()
        .copied()
        .filter(|r| current.is_none_or(|c| r.build > c))
        .collect();
    let mut changed: Vec<String> = Vec::new();
    // A local build has no place in the list, so only the newest notes.
    let take = if current.is_some() { newer.len() } else { 1 };
    for r in newer.iter().take(take) {
        if r.changes.is_empty() {
            changed.push(format!("{} (no notes)", r.title));
        }
        for c in &r.changes {
            if !changed.contains(c) {
                changed.push(c.clone());
            }
        }
    }
    let update = match current {
        Some(_) => newer.first().map(|r| r.to_json()),
        // A local build is never told it is behind, but can still install.
        None => None,
    };
    json!({
        "update": update,
        "latest": main.first().map(|r| r.to_json()),
        "changes": changed,
        "prs": releases.iter().filter(|r| r.pr.is_some()).map(Release::to_json).collect::<Vec<_>>(),
    })
}

// ---- Settings ---------------------------------------------------------------------

/// How often to look for updates, in minutes.
pub const INTERVALS: [u64; 7] = [15, 30, 60, 180, 360, 720, 1440];

pub fn settings_path() -> Option<PathBuf> {
    crate::files::autosave_path().map(|p| p.with_file_name("updates.json"))
}

/// The update settings with defaults filled in: check every hour, ask
/// before installing.
pub fn read_settings() -> Value {
    let saved: Value = settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    normalize(&saved)
}

fn normalize(saved: &Value) -> Value {
    let interval = saved["intervalMinutes"]
        .as_u64()
        .filter(|m| INTERVALS.contains(m))
        .unwrap_or(60);
    json!({
        "autoCheck": saved["autoCheck"] != false,
        "autoInstall": saved["autoInstall"] == true,
        "intervalMinutes": interval,
        // What `<name>.old.exe` holds, and what the exe file holds when an
        // installed build hasn't been started yet.
        "previous": saved["previous"].as_str(),
        "installed": saved["installed"].as_str(),
        // The newest changelog entry (pull request number) seen when the
        // changelog was last opened; newer ones are marked New.
        "changelogSeen": saved["changelogSeen"].as_u64(),
    })
}

/// Whether a build has been installed that this run isn't, so a restart
/// would start it.
pub fn pending(settings: &Value) -> bool {
    settings["installed"].as_str().is_some_and(|i| i != label())
}

/// The settings and this exe's details, for the menu.
pub fn status() -> Value {
    let settings = read_settings();
    let old = install_path().is_some_and(|e| old_path(&e).exists());
    json!({
        "settings": settings,
        "label": label(),
        "build": build(),
        "channel": channel(),
        "intervals": INTERVALS,
        "canGoBack": old,
        "pending": pending(&settings),
    })
}

pub fn write_settings(settings: &Value) -> Result<(), String> {
    let path = settings_path().ok_or("There is no settings folder")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&normalize(settings)).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

// ---- Swapping exes ------------------------------------------------------------------

/// Where this exe was started from, read once at start: after an update
/// renames the running exe, Windows may report its new name instead.
pub fn exe_path() -> Option<PathBuf> {
    static PATH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| std::env::current_exe().ok()).clone()
}

/// What an update replaces: the exe on Windows, the whole .app on a Mac
/// (or the bare program when it isn't in one, as in a local build).
pub fn install_path() -> Option<PathBuf> {
    let exe = exe_path()?;
    let app = bundle_of(&exe).unwrap_or(exe);
    Some(untranslocated(&app).unwrap_or(app))
}

/// Whether macOS is running this app from a hidden read-only copy (App
/// Translocation). It does that for a downloaded app still marked as
/// downloaded ("quarantined") that isn't signed by a paid Apple developer,
/// wherever the person put it.
pub fn translocated(path: &Path) -> bool {
    path.to_string_lossy().contains("/AppTranslocation/")
}

/// Where a translocated app really is, such as /Applications/….app.
#[cfg(target_os = "macos")]
fn untranslocated(app: &Path) -> Option<PathBuf> {
    if !translocated(app) {
        return None;
    }
    mac::original_path(app)
}

#[cfg(not(target_os = "macos"))]
fn untranslocated(_app: &Path) -> Option<PathBuf> {
    None
}

/// Takes the "downloaded" mark off the app the person opened (they have
/// already allowed it), so macOS stops running it from a temporary copy
/// and it can update itself. Run at start; does nothing elsewhere.
pub fn settle_in() {
    #[cfg(target_os = "macos")]
    if let Some(app) = install_path().filter(|p| p.extension().is_some_and(|e| e == "app")) {
        mac::clear_quarantine(&app);
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2_foundation::{NSString, NSURL};
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        // From <Security/SecTranslocate.h> (macOS 10.12+). Follows the
        // Create rule: the caller owns the returned URL.
        fn SecTranslocateCreateOriginalPathForURL(
            translocated: *const c_void,
            error: *mut *mut c_void,
        ) -> *mut c_void;
    }

    pub fn original_path(app: &Path) -> Option<PathBuf> {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&app.to_string_lossy()));
        // SAFETY: NSURL is toll-free bridged with CFURL; the returned URL
        // is owned by us and released when the Retained drops.
        let original: Retained<NSURL> = unsafe {
            let raw = SecTranslocateCreateOriginalPathForURL(
                Retained::as_ptr(&url).cast(),
                std::ptr::null_mut(),
            );
            Retained::from_raw(raw.cast())?
        };
        let path = PathBuf::from(original.path()?.to_string());
        (path != app && path.exists()).then_some(path)
    }

    pub fn clear_quarantine(app: &Path) {
        if super::translocated(app) {
            return;
        }
        let _ = std::process::Command::new("/usr/bin/xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(app)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// `…/Graphcalc.app` for `…/Graphcalc.app/Contents/MacOS/graphcalc`.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension()? == "app")
        .then(|| app.to_path_buf())
}

/// `graphcalc.old.exe` beside `graphcalc.exe` (or `Graphcalc.old.app`
/// beside `Graphcalc.app`): the build to go back to.
pub fn old_path(exe: &Path) -> PathBuf {
    sibling(exe, "old")
}

fn sibling(exe: &Path, tag: &str) -> PathBuf {
    let stem = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("graphcalc");
    let ext = exe.extension().and_then(|s| s.to_str()).unwrap_or("exe");
    exe.with_file_name(format!("{stem}.{tag}.{ext}"))
}

/// Removes a file, or a folder such as an .app with everything in it.
fn remove(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Puts the downloaded exe `new` in place of `exe`, keeping `exe` as the
/// old build. With `keep_old` (a build installed but not yet started is
/// being replaced) the old build, the one running, stays. Nothing changes
/// if any step fails.
pub fn swap_in(exe: &Path, new: &Path, keep_old: bool) -> Result<(), String> {
    let old = old_path(exe);
    if keep_old && old.exists() {
        remove(exe).map_err(|e| format!("Couldn't replace the waiting build: {e}"))?;
        return std::fs::rename(new, exe)
            .map_err(|e| format!("Couldn't put the new build in place: {e}"));
    }
    if old.exists() {
        remove(&old).map_err(|e| {
            format!(
                "Couldn't remove the previous build ({}): {e}. Close any other copy of the app and try again.",
                old.display()
            )
        })?;
    }
    std::fs::rename(exe, &old).map_err(|e| format!("Couldn't move the running app aside: {e}"))?;
    if let Err(e) = std::fs::rename(new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("Couldn't put the new build in place: {e}"));
    }
    Ok(())
}

/// Swaps `exe` and its old build, so going back twice returns.
pub fn swap_back(exe: &Path) -> Result<(), String> {
    let old = old_path(exe);
    if !old.exists() {
        return Err("There is no previous build to go back to".into());
    }
    let spare = sibling(exe, "swap");
    let _ = remove(&spare);
    std::fs::rename(exe, &spare)
        .map_err(|e| format!("Couldn't move the running app aside: {e}"))?;
    if let Err(e) = std::fs::rename(&old, exe) {
        let _ = std::fs::rename(&spare, exe);
        return Err(format!("Couldn't put the previous build back: {e}"));
    }
    std::fs::rename(&spare, &old).map_err(|e| e.to_string())
}

/// An error when a download is shorter (or longer) than the server said.
pub fn check_size(got: usize, expected: Option<usize>) -> Result<(), String> {
    match expected {
        Some(n) if n != got => Err(format!(
            "The download was cut short ({:.1} of {:.1} MB). Try again",
            got as f64 / 1e6,
            n as f64 / 1e6
        )),
        _ => Ok(()),
    }
}

/// Whether `bytes` looks like a Windows program.
pub fn is_exe(bytes: &[u8]) -> bool {
    bytes.len() > 1_000_000 && bytes.starts_with(b"MZ")
}

/// Whether `bytes` looks like a complete zip (the Mac build).
pub fn is_zip(bytes: &[u8]) -> bool {
    bytes.len() > 1_000_000 && bytes.starts_with(b"PK\x03\x04")
}

// ---- GitHub ----------------------------------------------------------------------

#[cfg(gui)]
fn agent(timeout: u64) -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout(std::time::Duration::from_secs(timeout))
        .user_agent("graphcalc-updater")
        .build())
}

/// Reads the releases and says what the menu should offer, as JSON for
/// the panel.
#[cfg(gui)]
pub fn check() -> Value {
    let fetched = agent(20).and_then(|a| {
        a.get(&format!(
            "https://api.github.com/repos/{REPO}/releases?per_page=50"
        ))
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(403, _) | ureq::Error::Status(429, _) => {
                "GitHub is limiting checks for now; try again in a while".to_string()
            }
            e => format!("Couldn't reach GitHub: {e}"),
        })?
        .into_string()
        .map_err(|e| e.to_string())
    });
    match fetched.and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())) {
        Ok(list) => {
            let mut out = summarize(&parse_releases(&list), build());
            out["ok"] = json!(true);
            out
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// Downloads the exe at `url`, swaps it in so the next start runs it, and
/// remembers which build is where. `what` is the build's label.
#[cfg(gui)]
pub fn install(url: &str, what: &str) -> Value {
    let mut settings = read_settings();
    let waiting = pending(&settings);
    match download_and_swap(url, waiting) {
        Ok(()) => {
            if !waiting {
                settings["previous"] = json!(label());
            }
            settings["installed"] = json!(what);
            let _ = write_settings(&settings);
            json!({ "ok": true, "label": what, "status": status() })
        }
        Err(e) => json!({ "ok": false, "error": e, "status": status() }),
    }
}

/// Swaps the exe with the previous build and remembers which is where.
pub fn go_back() -> Value {
    let mut settings = read_settings();
    let result = install_path()
        .ok_or_else(|| "Couldn't tell where the app is".to_string())
        .and_then(|exe| swap_back(&exe));
    match result {
        Ok(()) => {
            let at_exe = if pending(&settings) {
                settings["installed"].as_str().map(str::to_owned)
            } else {
                Some(label())
            };
            let back = settings["previous"].clone();
            settings["previous"] = json!(at_exe);
            settings["installed"] = if back.is_null() {
                json!("the previous build")
            } else {
                back.clone()
            };
            let _ = write_settings(&settings);
            json!({ "ok": true, "label": settings["installed"], "status": status() })
        }
        Err(e) => json!({ "ok": false, "error": e, "status": status() }),
    }
}

#[cfg(gui)]
fn download_and_swap(url: &str, keep_old: bool) -> Result<(), String> {
    use std::io::Read;
    if !url.starts_with(&format!("https://github.com/{REPO}/releases/download/")) {
        return Err("That download isn't one of this app's builds".into());
    }
    let exe = install_path().ok_or("Couldn't tell where the app is")?;
    let mut bytes = Vec::new();
    let response = agent(300)?
        .get(url)
        .call()
        .map_err(|e| format!("The download failed: {e}"))?;
    let expected: Option<usize> = response
        .header("Content-Length")
        .and_then(|n| n.trim().parse().ok());
    response
        .into_reader()
        .take(500_000_000)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("The download failed: {e}"))?;
    // A dropped connection can end a download early without an error.
    check_size(bytes.len(), expected)?;
    let new = sibling(&exe, "new");
    if Platform::current() == Platform::Mac {
        unpack_app(&exe, &bytes, &new)?;
    } else {
        if !is_exe(&bytes) {
            return Err("The download wasn't a complete program".into());
        }
        std::fs::write(&new, &bytes).map_err(|e| format!("Couldn't save the download: {e}"))?;
    }
    swap_in(&exe, &new, keep_old).inspect_err(|_| {
        let _ = remove(&new);
    })
}

/// Unzips the Mac build beside the running app and leaves its .app at
/// `new`. The zip is opened with the Mac's own `ditto`, which keeps the
/// app's permissions and signature as they were packed.
#[cfg(gui)]
fn unpack_app(app: &Path, bytes: &[u8], new: &Path) -> Result<(), String> {
    if app.extension().is_none_or(|e| e != "app") {
        return Err("Only the packaged Mac app can update itself".into());
    }
    if translocated(app) {
        return Err(format!(
            "macOS is running the app from a temporary copy. Quit it, run \
             xattr -dr com.apple.quarantine \"/Applications/{}\" in Terminal, \
             open it again and try again",
            app.file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default()
        ));
    }
    if !is_zip(bytes) {
        return Err("The download wasn't a complete app".into());
    }
    let dir = app.parent().ok_or("Couldn't tell where the app is")?;
    let work = dir.join(format!(".graphcalc-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let result = (|| {
        std::fs::create_dir_all(&work).map_err(|e| {
            format!(
                "Couldn't write beside the app in {} ({e}). Move it to Applications and try again",
                dir.display()
            )
        })?;
        let zip = work.join(MAC_ASSET);
        std::fs::write(&zip, bytes).map_err(|e| format!("Couldn't save the download: {e}"))?;
        let out = work.join("unpacked");
        let status = std::process::Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&zip)
            .arg(&out)
            .status()
            .map_err(|e| format!("Couldn't unzip the download: {e}"))?;
        if !status.success() {
            return Err("Couldn't unzip the download".to_string());
        }
        let unpacked = std::fs::read_dir(&out)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .ok_or("The download had no app in it")?;
        if !unpacked.join("Contents/MacOS/graphcalc").is_file() {
            return Err("The download wasn't a complete app".into());
        }
        let _ = remove(new);
        std::fs::rename(&unpacked, new)
            .map_err(|e| format!("Couldn't put the new build in place: {e}"))
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, body: &str, prerelease: bool) -> Value {
        json!({
            "tag_name": tag,
            "name": if prerelease { format!("PR {tag}") } else { format!("Build {tag}") },
            "body": body,
            "draft": false,
            "prerelease": prerelease,
            "published_at": "2026-11-30T12:00:00Z",
            "assets": [{
                "name": "graphcalc.exe",
                "browser_download_url": format!("https://github.com/{REPO}/releases/download/{tag}/graphcalc.exe"),
            }],
        })
    }

    /// Releases as a Windows build reads them (their assets are .exe).
    fn sample() -> Vec<Release> {
        parse_releases_for(&json!([
            release("pr-66", "<!-- build 415 -->\nRead x(12-2x)^2 right\n\n* Add sgn(x)\n* Bind powers to the bracket", true),
            release(
                "build-414",
                "<!-- build 414 -->\n## What's Changed\n* Daily problems archive by @7thboulder in https://github.com/x/y/pull/63\n\n**Full Changelog**: https://github.com/x/y/compare/a...b",
                false,
            ),
            release("build-410", "<!-- build 410 -->\n* Hat accents by @7thboulder in https://github.com/x/y/pull/61", false),
            release("build-400", "<!-- build 400 -->\n", false),
            json!({"tag_name": "notes-only", "body": "", "assets": []}),
        ]), Platform::Windows)
    }

    #[test]
    fn short_downloads_are_refused() {
        assert!(check_size(10, Some(10)).is_ok());
        assert!(check_size(10, None).is_ok());
        assert!(check_size(9, Some(10)).is_err());
    }

    #[test]
    fn reads_releases() {
        let r = sample();
        assert_eq!(
            r.iter().map(|r| r.build).collect::<Vec<_>>(),
            [415, 414, 410, 400]
        );
        assert_eq!(r[0].pr, Some(66));
        assert_eq!(r[0].changes, ["Add sgn(x)", "Bind powers to the bracket"]);
        assert_eq!(r[1].changes, ["Daily problems archive"]);
        assert_eq!(r[0].label(), "Build 415 (PR #66)");
        assert_eq!(r[1].label(), "Build 414");
    }

    #[test]
    fn offers_newer_main_builds_with_every_change() {
        let s = summarize(&sample(), Some(405));
        assert_eq!(s["update"]["build"], 414);
        assert_eq!(
            s["changes"],
            json!(["Daily problems archive", "Hat accents"])
        );
        assert_eq!(s["prs"][0]["pr"], 66);
        // Up to date.
        let s = summarize(&sample(), Some(414));
        assert!(s["update"].is_null());
        assert_eq!(s["latest"]["build"], 414);
        // A PR build newer than every main build isn't behind.
        assert!(summarize(&sample(), Some(415))["update"].is_null());
        // A local build is never told it is behind.
        assert!(summarize(&sample(), None)["update"].is_null());
    }

    #[test]
    fn builds_without_notes_still_say_something() {
        let s = summarize(&sample(), Some(399));
        let changes = s["changes"].as_array().unwrap();
        assert!(changes
            .iter()
            .any(|c| c.as_str().unwrap().contains("no notes")));
    }

    #[test]
    fn each_platform_takes_only_its_own_build() {
        let both = json!([{
            "tag_name": "build-500",
            "name": "Build 500",
            "body": "<!-- build 500 -->",
            "assets": [
                {"name": MAC_ASSET, "browser_download_url": "https://example.com/mac.zip"},
                {"name": "graphcalc.exe", "browser_download_url": "https://example.com/win.exe"},
            ],
        }, {
            "tag_name": "build-501",
            "name": "Build 501 (Mac only)",
            "body": "<!-- build 501 -->",
            "assets": [{"name": MAC_ASSET, "browser_download_url": "https://example.com/mac2.zip"}],
        }, {
            "tag_name": "build-502",
            "name": "Build 502 (Windows only)",
            "body": "<!-- build 502 -->",
            "assets": [{"name": "graphcalc.exe", "browser_download_url": "https://example.com/win2.exe"}],
        }]);
        let win = parse_releases_for(&both, Platform::Windows);
        assert_eq!(win.iter().map(|r| r.build).collect::<Vec<_>>(), [502, 500]);
        assert!(win.iter().all(|r| r.exe.ends_with(".exe")));
        let mac = parse_releases_for(&both, Platform::Mac);
        assert_eq!(mac.iter().map(|r| r.build).collect::<Vec<_>>(), [501, 500]);
        assert!(mac.iter().all(|r| r.exe.ends_with(".zip")));
        // The old Windows rule, an asset ending in .exe, never matches the zip.
        assert!(!MAC_ASSET.ends_with(".exe"));
    }

    #[test]
    fn finds_the_app_bundle() {
        assert_eq!(
            bundle_of(Path::new(
                "/Applications/Graphcalc.app/Contents/MacOS/graphcalc"
            )),
            Some(PathBuf::from("/Applications/Graphcalc.app"))
        );
        assert_eq!(bundle_of(Path::new("/usr/local/bin/graphcalc")), None);
        assert_eq!(
            old_path(Path::new("/Applications/Graphcalc.app")),
            PathBuf::from("/Applications/Graphcalc.old.app")
        );
        assert_eq!(
            old_path(Path::new("/x/graphcalc.exe")).file_name().unwrap(),
            "graphcalc.old.exe"
        );
    }

    #[test]
    fn swaps_whole_app_folders() {
        let dir = std::env::temp_dir().join(format!("graphcalc-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = dir.join("Graphcalc.app");
        let new = dir.join("Graphcalc.new.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::create_dir_all(new.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/v"), "one").unwrap();
        std::fs::write(new.join("Contents/v"), "two").unwrap();
        swap_in(&app, &new, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(app.join("Contents/v")).unwrap(),
            "two"
        );
        std::fs::create_dir_all(new.join("Contents")).unwrap();
        std::fs::write(new.join("Contents/v"), "three").unwrap();
        swap_in(&app, &new, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(old_path(&app).join("Contents/v")).unwrap(),
            "two"
        );
        swap_back(&app).unwrap();
        assert_eq!(
            std::fs::read_to_string(app.join("Contents/v")).unwrap(),
            "two"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn labels() {
        assert_eq!(describe(Some(12), Some("main")), "Build 12");
        assert_eq!(describe(Some(12), Some("pr-7")), "Build 12 (PR #7)");
        assert_eq!(describe(None, None), "Local build");
    }

    #[test]
    fn settings_defaults_and_limits() {
        let s = normalize(&Value::Null);
        assert_eq!(s["autoCheck"], true);
        assert_eq!(s["autoInstall"], false);
        assert_eq!(s["intervalMinutes"], 60);
        let s = normalize(&json!({"autoCheck": false, "autoInstall": true, "intervalMinutes": 15}));
        assert_eq!(
            (
                s["autoCheck"].clone(),
                s["autoInstall"].clone(),
                s["intervalMinutes"].clone()
            ),
            (json!(false), json!(true), json!(15))
        );
        assert_eq!(
            normalize(&json!({"intervalMinutes": 7}))["intervalMinutes"],
            60
        );
        assert!(normalize(&Value::Null)["changelogSeen"].is_null());
        assert_eq!(
            normalize(&json!({"changelogSeen": 110}))["changelogSeen"],
            110
        );
    }

    #[test]
    fn swaps_and_swaps_back() {
        let dir = std::env::temp_dir().join(format!("graphcalc-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("graphcalc.exe");
        let new = dir.join("graphcalc.new.exe");
        std::fs::write(&exe, "one").unwrap();
        std::fs::write(&new, "two").unwrap();
        swap_in(&exe, &new, false).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(old_path(&exe)).unwrap(), "one");
        assert!(!new.exists());
        swap_back(&exe).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(old_path(&exe)).unwrap(), "two");
        // A second update replaces the old build.
        std::fs::write(&new, "three").unwrap();
        swap_in(&exe, &new, false).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "three");
        assert_eq!(std::fs::read_to_string(old_path(&exe)).unwrap(), "one");
        // Replacing a build that hasn't started yet keeps the running one.
        std::fs::write(&new, "four").unwrap();
        swap_in(&exe, &new, true).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "four");
        assert_eq!(std::fs::read_to_string(old_path(&exe)).unwrap(), "one");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recognizes_programs() {
        let mut exe = vec![0u8; 2_000_000];
        exe[0] = b'M';
        exe[1] = b'Z';
        assert!(is_exe(&exe));
        assert!(!is_exe(b"MZ"));
        assert!(!is_exe(&vec![0u8; 2_000_000]));
    }
}
