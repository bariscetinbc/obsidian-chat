use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=chromium_helper/obsidian_chromium_view.cpp");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "linux" {
        return;
    }

    // Check if Qt6WebEngineWidgets development headers & libraries are installed.
    // When available, compile the sleek embedded Chromium helper binary right next to
    // `obsidian-chat` so Linux gets full Chromium WebRTC (Microsoft Teams voice/video calls!).
    // When absent (e.g. minimal CI containers), succeed silently so WebKitGTK fallback works.
    let Ok(cflags_out) = Command::new("pkg-config")
        .args(["--cflags", "Qt6WebEngineWidgets"])
        .output()
    else {
        return;
    };
    if !cflags_out.status.success() {
        return;
    }
    let Ok(libs_out) = Command::new("pkg-config")
        .args(["--libs", "Qt6WebEngineWidgets"])
        .output()
    else {
        return;
    };
    if !libs_out.status.success() {
        return;
    }

    let compiler = ["g++", "clang++"]
        .into_iter()
        .find(|cc| {
            Command::new(cc)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
        });
    let Some(cc) = compiler else {
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    // Place `obsidian-chromium-view` inside target/<profile>/ right alongside `obsidian-chat`.
    // Walk up until we pass the `build` directory so this works across all Cargo layouts.
    let target_profile_dir = out_dir
        .ancestors()
        .find(|p| p.file_name().and_then(|n| n.to_str()) == Some("build"))
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .unwrap_or_else(|| out_dir.clone());
    let helper_bin = target_profile_dir.join("obsidian-chromium-view");

    let mut cmd = Command::new(cc);
    cmd.args([
        "-std=c++17",
        "-O2",
        "-fPIC",
        "chromium_helper/obsidian_chromium_view.cpp",
        "-o",
    ]);
    cmd.arg(&helper_bin);

    let cflags = String::from_utf8_lossy(&cflags_out.stdout);
    for tok in cflags.split_whitespace() {
        cmd.arg(tok);
    }
    let libs = String::from_utf8_lossy(&libs_out.stdout);
    for tok in libs.split_whitespace() {
        cmd.arg(tok);
    }

    match cmd.status() {
        Ok(st) if st.success() => {}
        Ok(st) => {
            println!(
                "cargo:warning=Could not compile optional Chromium helper (exit {st}); Linux will fall back to WebKitGTK."
            );
        }
        Err(err) => {
            println!(
                "cargo:warning=Could not invoke {cc} for optional Chromium helper ({err}); Linux will fall back to WebKitGTK."
            );
        }
    }
}
