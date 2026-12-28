use gpin::app_icon::{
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
fn macos_and_windows_icon_assets_and_ci_workflow_are_valid() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let icns_path = manifest_dir.join("assets/AppIcon.icns");
    let ico_path = manifest_dir.join("assets/app_icon.ico");
    let rc_path = manifest_dir.join("assets/windows_icon.rc");
    let plist_path = manifest_dir.join("assets/Info.plist");
    let ci_workflow_path = manifest_dir.join(".github/workflows/ci.yml");
    let pr_merge_workflow_path = manifest_dir.join(".github/workflows/pr-merge.yml");
    let release_workflow_path = manifest_dir.join(".github/workflows/release.yml");

    let icns_bytes = std::fs::read(&icns_path).expect("assets/AppIcon.icns must exist");
    assert!(icns_bytes.len() > 8);
    assert_eq!(&icns_bytes[..4], b"icns");
    let declared_len = u32::from_be_bytes(icns_bytes[4..8].try_into().unwrap()) as usize;
    assert_eq!(declared_len, icns_bytes.len());

    let ico_bytes = std::fs::read(&ico_path).expect("assets/app_icon.ico must exist");
    assert!(ico_bytes.len() > 6);
    // Windows ICONDIR header: reserved=0 (u16 LE), type=1 (u16 LE), image_count >= 1
    assert_eq!(&ico_bytes[0..4], &[0, 0, 1, 0]);
    let ico_count = u16::from_le_bytes([ico_bytes[4], ico_bytes[5]]);
    assert!(ico_count >= 1);

    let rc_text = std::fs::read_to_string(&rc_path).expect("assets/windows_icon.rc must exist");
    assert!(rc_text.contains("ICON"));
    assert!(rc_text.contains("app_icon.ico"));

    let plist_text = std::fs::read_to_string(&plist_path).expect("assets/Info.plist must exist");
    assert!(plist_text.contains("<key>CFBundleIconFile</key>"));
    assert!(plist_text.contains("<string>AppIcon</string>"));

    let ci_workflow =
        std::fs::read_to_string(&ci_workflow_path).expect(".github/workflows/ci.yml must exist");
    for required in [
        "runs-on: ubuntu-latest",
        "actions/checkout@v6",
        "docker/build-push-action@v6",
        "docker run --rm",
        "cargo check",
        "cargo clippy",
        "cargo test",
    ] {
        assert!(
            ci_workflow.contains(required),
            "CI workflow must contain {required}"
        );
    }
    for forbidden in [
        "macos-15",
        "windows-latest",
        "cargo build --release",
        "upload-artifact",
    ] {
        assert!(
            !ci_workflow.contains(forbidden),
            "CI workflow must run tests only on Linux and not build release artifacts ({forbidden})"
        );
    }

    let pr_merge_workflow = std::fs::read_to_string(&pr_merge_workflow_path)
        .expect(".github/workflows/pr-merge.yml must exist");
    for required in [
        "runs-on: ubuntu-latest",
        "types: [closed]",
        "github.event.pull_request.merged == true",
        "actions/checkout@v6",
        "docker/build-push-action@v6",
        "docker run --rm",
        "cargo check --offline --locked",
        "cargo clippy --offline --locked",
        "cargo test --offline --locked",
    ] {
        assert!(
            pr_merge_workflow.contains(required),
            "PR merge workflow must contain {required}"
        );
    }
    for forbidden in [
        "macos-15",
        "windows-latest",
        "cargo build --release",
        "upload-artifact",
        "gh release create",
        "SHA256SUMS.txt",
    ] {
        assert!(
            !pr_merge_workflow.contains(forbidden),
            "PR merge workflow must run tests only on Linux and not build/publish releases ({forbidden})"
        );
    }

    let dockerfile_text = std::fs::read_to_string(manifest_dir.join("Dockerfile"))
        .expect("Dockerfile must exist");
    for required in [
        "cargo-chef",
        "cargo chef prepare",
        "cargo chef cook --locked --all-targets",
        "libgtk-3-dev",
        "libwebkit2gtk-4.1-dev",
        "libsoup-3.0-dev",
    ] {
        assert!(
            dockerfile_text.contains(required),
            "Dockerfile must contain {required}"
        );
    }

    let docker_cache_workflow =
        std::fs::read_to_string(manifest_dir.join(".github/workflows/docker-cache.yml"))
            .expect(".github/workflows/docker-cache.yml must exist");
    for required in [
        "packages: write",
        "docker/build-push-action@v6",
        "ghcr.io",
        "type=gha",
    ] {
        assert!(
            docker_cache_workflow.contains(required),
            "Docker cache workflow must contain {required}"
        );
    }

    let compose_text = std::fs::read_to_string(manifest_dir.join("docker-compose.yml"))
        .expect("docker-compose.yml must exist");
    for required in [
        "dockerfile: Dockerfile",
        "target: ci",
        "cargo check --offline --locked",
        "cargo clippy --offline --locked",
        "cargo test --offline --locked",
    ] {
        assert!(
            compose_text.contains(required),
            "docker-compose.yml must contain {required}"
        );
    }

    let release_workflow = std::fs::read_to_string(&release_workflow_path)
        .expect(".github/workflows/release.yml must exist");
    let release_test_section = release_workflow
        .split("  build-macos:")
        .next()
        .expect("release.yml must define test job before build-macos");
    assert!(release_test_section.contains("runs-on: ubuntu-latest"));
    assert!(
        !release_test_section.contains("macos-15")
            && !release_test_section.contains("windows-latest"),
        "Release test job must run only on Linux"
    );
    for required in [
        "macos-15",
        "ubuntu-latest",
        "windows-latest",
        "release:",
        "types: [published]",
        "github.event_name == 'release'",
        "github.event.release.tag_name",
        "EVENT_RELEASE_TAG",
        "- \"v*\"",
        "- \"[0-9]*.[0-9]*.[0-9]*\"",
        "startsWith(github.ref, 'refs/tags/')",
        "types: [closed]",
        "github.event.pull_request.merged == true",
        "contents: write",
        "actions/checkout@v6",
        "actions/upload-artifact@v7",
        "actions/download-artifact@v7",
        "Swatinem/rust-cache@v2",
        "docker/build-push-action@v6",
        "aarch64-apple-darwin",
        "x86_64-pc-windows-msvc",
        "needs: [build-macos, build-linux, build-windows]",
        "SDKROOT",
        "gPin.app",
        "codesign --force --deep --sign - \"$APP_DIR\"",
        "codesign --verify --deep --strict",
        "gpin.exe",
        "gpin-macos-arm64.zip",
        "gpin-macos-arm64.dmg",
        "gpin-linux-x86_64.tar.gz",
        "gpin-linux-x86_64.deb",
        "gpin-windows-x86_64.zip",
        "gpin-windows-x86_64-setup.exe",
        "packaging/macos/build-dmg.sh",
        "packaging/linux/build-deb.sh",
        "packaging\\windows\\installer.iss",
        "SHA256SUMS.txt",
        "gh release create",
        "--prerelease",
    ] {
        assert!(
            release_workflow.contains(required),
            "Release workflow must contain {required}"
        );
    }

    let mac_dmg_script = std::fs::read_to_string(manifest_dir.join("packaging/macos/build-dmg.sh"))
        .expect("packaging/macos/build-dmg.sh must exist");
    for required in ["hdiutil create", "-volname \"gPin\"", "/Applications"] {
        assert!(
            mac_dmg_script.contains(required),
            "macOS DMG script must contain {required}"
        );
    }

    let deb_script = std::fs::read_to_string(manifest_dir.join("packaging/linux/build-deb.sh"))
        .expect("packaging/linux/build-deb.sh must exist");
    for required in [
        "dpkg-deb",
        "libwebkit2gtk-4.1-0",
        "libgtk-3-0t64 | libgtk-3-0",
        "libsoup-3.0-0",
        "gpin.desktop",
    ] {
        assert!(
            deb_script.contains(required),
            "Linux .deb script must contain {required}"
        );
    }

    let desktop_entry =
        std::fs::read_to_string(manifest_dir.join("packaging/linux/gpin.desktop"))
            .expect("packaging/linux/gpin.desktop must exist");
    for required in [
        "[Desktop Entry]",
        "Exec=/usr/bin/gpin",
        "Icon=gpin",
    ] {
        assert!(
            desktop_entry.contains(required),
            "Linux .desktop file must contain {required}"
        );
    }

    let iss_script = std::fs::read_to_string(manifest_dir.join("packaging/windows/installer.iss"))
        .expect("packaging/windows/installer.iss must exist");
    for required in [
        "[Setup]",
        "OutputBaseFilename=gpin-windows-x86_64-setup",
        "SetupIconFile=..\\..\\assets\\app_icon.ico",
        "gpin.exe",
        "[Icons]",
    ] {
        assert!(
            iss_script.contains(required),
            "Windows Inno Setup script must contain {required}"
        );
    }

    for (name, workflow, source) in [
        ("Dockerfile", &dockerfile_text, "Dockerfile"),
        ("ci.yml", &ci_workflow, ".github/workflows/ci.yml"),
        ("pr-merge.yml", &pr_merge_workflow, ".github/workflows/pr-merge.yml"),
        ("release.yml", &release_workflow, ".github/workflows/release.yml"),
    ] {
        let _ = source;
        if name == "Dockerfile" {
            for webkit_pkg in [
                "libgtk-3-dev",
                "libwebkit2gtk-4.1-dev",
                "libsoup-3.0-dev",
            ] {
                assert!(
                    workflow.contains(webkit_pkg),
                    "{name} must install {webkit_pkg} for WebKitGTK WebView auth on Linux"
                );
            }
            continue;
        }
        assert!(
            workflow.contains("docker/build-push-action@v6"),
            "{name} must use Docker buildx workflow for Linux jobs"
        );
        assert!(
            !workflow.contains("macos-15-intel") && !workflow.contains("x86_64-apple-darwin"),
            "{name} must target only macOS ARM runners (macos-15 / aarch64-apple-darwin)"
        );
        for deprecated in [
            "actions/checkout@v4",
            "actions/cache@v4",
            "actions/upload-artifact@v4",
            "actions/download-artifact@v4",
        ] {
            assert!(
                !workflow.contains(deprecated),
                "{name} must not use Node 20 action {deprecated}"
            );
        }
    }
}
