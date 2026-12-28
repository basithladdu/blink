//! What is different when Blink came from the Microsoft Store. Windows then keeps the app's own
//! files apart, so other apps see them only by their real path, and updates come from the Store.

use std::path::PathBuf;

/// The package's family name, such as `Publisher.Blink_abc123`. None for a normal install.
#[cfg(windows)]
pub fn family() -> Option<&'static str> {
    static FAMILY: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    FAMILY
        .get_or_init(|| {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let found = unsafe {
                windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName(&mut len, name.as_mut_ptr())
            } == 0;
            found.then(|| String::from_utf16_lossy(&name[..(len as usize).saturating_sub(1)]))
        })
        .as_deref()
}

#[cfg(not(windows))]
pub fn family() -> Option<&'static str> {
    None
}

/// The package's own folder `name` (`LocalState` or `TempState`), by the path every app can open.
pub fn folder(name: &str) -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(local.join("Packages").join(family()?).join(name))
}

/// Where files wait that other apps are given, as when a screenshot is dragged into a chat.
pub fn temp() -> PathBuf {
    folder("TempState").unwrap_or_else(std::env::temp_dir).join("Blink")
}

/// Start with Windows for a Store app: a switch Windows keeps, also shown in its own settings.
#[cfg(windows)]
pub mod startup {
    use windows::{ApplicationModel::{StartupTask, StartupTaskState}, core::h};

    fn task() -> windows::core::Result<StartupTask> {
        StartupTask::GetAsync(h!("Blink"))?.get()
    }

    /// Asked on a thread of its own: waiting for Windows on a window's thread could lock both.
    fn apart(ask: impl FnOnce() -> bool + Send + 'static) -> bool {
        std::thread::spawn(ask).join().unwrap_or(false)
    }

    pub fn on() -> bool {
        apart(is_on)
    }

    fn is_on() -> bool {
        task().and_then(|task| task.State()).is_ok_and(|state| {
            state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy
        })
    }

    /// False when Windows keeps it as it was: turned off in Task Manager, only the person can undo that.
    pub fn set(want: bool) -> bool {
        let change = move || -> windows::core::Result<()> {
            let task = task()?;
            if want { task.RequestEnableAsync()?.get().map(|_| ()) } else { task.Disable() }
        };
        apart(move || change().is_ok() && is_on() == want)
    }
}
