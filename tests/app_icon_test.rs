use grab_pinterest::app_icon::{
    APP_ICON_PNG, apply_macos_dock_icon, decode_app_icon_rgba, load_window_icon,
};
use std::path::Path;

#[test]
fn embedded_app_icon_decodes_to_1024_rgba() {
    assert!(APP_ICON_PNG.starts_with(b"\x89PNG\r\n\x1a\n"));

    let rgba = decode_app_icon_rgba(APP_ICON_PNG).expect("icon PNG should decode");
    assert_eq!(rgba.dimensions(), (1024, 1024));

    // Outer corner of the macOS squircle should remain transparent, while the center is opaque.
    assert_eq!(rgba.get_pixel(4, 4)[3], 0);
    assert_eq!(rgba.get_pixel(512, 512)[3], 255);

    let window_icon = load_window_icon().expect("window icon should load");
    assert_eq!(window_icon.dimensions(), (1024, 1024));
}

#[test]
fn decode_app_icon_rejects_invalid_bytes() {
    assert!(decode_app_icon_rgba(b"not a png").is_err());
    assert!(!apply_macos_dock_icon(b"not a png"));
}

#[test]
fn macos_bundle_icon_and_plist_assets_exist_and_are_valid() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let icns_path = manifest_dir.join("assets/AppIcon.icns");
    let plist_path = manifest_dir.join("assets/Info.plist");

    let icns_bytes = std::fs::read(&icns_path).expect("assets/AppIcon.icns must exist");
    assert!(icns_bytes.len() > 8);
    assert_eq!(&icns_bytes[..4], b"icns");
    let declared_len = u32::from_be_bytes(icns_bytes[4..8].try_into().unwrap()) as usize;
    assert_eq!(declared_len, icns_bytes.len());

    let plist_text = std::fs::read_to_string(&plist_path).expect("assets/Info.plist must exist");
    assert!(plist_text.contains("<key>CFBundleIconFile</key>"));
    assert!(plist_text.contains("<string>AppIcon</string>"));
}
