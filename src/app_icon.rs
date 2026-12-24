use anyhow::Context as _;
use image::{ImageFormat, RgbaImage};
use std::sync::Arc;

pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/app_icon.png");

pub fn decode_app_icon_rgba(bytes: &[u8]) -> anyhow::Result<Arc<RgbaImage>> {
    let decoded = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .context("Не удалось декодировать иконку приложения PNG")?;
    Ok(Arc::new(decoded.into_rgba8()))
}

pub fn load_window_icon() -> Option<Arc<RgbaImage>> {
    decode_app_icon_rgba(APP_ICON_PNG).ok()
}

#[cfg(target_os = "macos")]
pub fn apply_macos_dock_icon(bytes: &[u8]) -> bool {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let data = NSData::with_bytes(bytes);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return false;
    };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: `image` is a valid non-null NSImage constructed from PNG bytes.
    unsafe {
        app.setApplicationIconImage(Some(&image));
    }
    true
}

#[cfg(not(target_os = "macos"))]
pub fn apply_macos_dock_icon(_bytes: &[u8]) -> bool {
    false
}
