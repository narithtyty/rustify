//! Keeps macOS awake and out of App Nap while Rustify is playing.
//!
//! On a locked screen the window gets no frames and, between tracks, the
//! audio output can briefly be gone. macOS then considers the app idle and
//! lets the Mac sleep (with a short idle-sleep delay the next track never
//! starts). Hold a real PreventUserIdleSystemSleep assertion through the
//! player and hold an NSProcessInfo activity so loading the next track is
//! not throttled while the window is occluded.

use std::time::Duration;

/// Keeps this process out of App Nap for its whole lifetime. Allows the
/// system to sleep when nothing is playing; playback itself holds the sleep
/// assertion below.
pub fn prevent_app_nap() {
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        use objc2_foundation::NSString;

        let cls = objc2::class!(NSProcessInfo);
        let info: *mut AnyObject = msg_send![cls, processInfo];
        if info.is_null() {
            return;
        }
        // NSActivityUserInitiatedAllowingIdleSystemSleep:
        // NSActivityUserInitiated (0x00FFFFFF) without
        // NSActivityIdleSystemSleepDisabled (1 << 20).
        let options: u64 = 0x00EFFFFF;
        let reason = NSString::from_str("Rustify playback");
        let activity: *mut AnyObject =
            msg_send![info, beginActivityWithOptions: options, reason: &*reason];
        if !activity.is_null() {
            // The activity ends when the token is released; keep it for the
            // lifetime of the process.
            let _: *mut AnyObject = msg_send![activity, retain];
        }
    }
}

/// Watches the player on macOS and holds a PreventUserIdleSystemSleep
/// assertion (through `caffeinate -i -w <pid>`) while music is playing or
/// loading. A short grace period covers the gap between two tracks.
pub fn watch(player: rustify_player::Player) {
    #[cfg(target_os = "macos")]
    std::thread::spawn(move || {
        const GRACE: Duration = Duration::from_secs(30);
        let mut wake: Option<std::process::Child> = None;
        let mut idle_since: Option<std::time::Instant> = None;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let state = player.snapshot();
            let active = state.is_playing() || state.audio_loading;
            if active {
                idle_since = None;
                if wake.is_none() {
                    let pid = std::process::id().to_string();
                    wake = std::process::Command::new("/usr/bin/caffeinate")
                        .args(["-i", "-w", &pid])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .ok();
                }
            } else if wake.is_some() {
                let since = *idle_since.get_or_insert_with(std::time::Instant::now);
                if since.elapsed() >= GRACE {
                    if let Some(mut child) = wake.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    idle_since = None;
                }
            }
        }
    });
    #[cfg(not(target_os = "macos"))]
    let _ = player;
}
