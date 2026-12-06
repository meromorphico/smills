use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const VC_DLL_NAMES: &[&str] = &[
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "msvcp140.dll",
    "vcomp140.dll",
];

fn vc_arch_dir(target_arch: &str) -> &'static str {
    match target_arch {
        "x86" => "x86",
        "aarch64" => "arm64",
        _ => "x64",
    }
}

fn parse_version_parts(name: &str) -> Vec<u64> {
    name.split('.')
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

fn find_dll_in_redist_arch(arch_dir: &Path, dll_name: &str) -> Option<PathBuf> {
    if !arch_dir.is_dir() {
        return None;
    }
    let direct = arch_dir.join(dll_name);
    if direct.is_file() {
        return Some(direct);
    }

    let mut sub_dirs = subdirs(arch_dir);
    sub_dirs.sort();
    for sub in sub_dirs {
        let folder_name = sub
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if folder_name.contains("debug") || folder_name.contains("onecore") {
            continue;
        }
        let cand = sub.join(dll_name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

fn find_dll_in_redist_root(redist_root: &Path, arch_subdir: &str, dll_name: &str) -> Option<PathBuf> {
    if let Some(found) = find_dll_in_redist_arch(&redist_root.join(arch_subdir), dll_name) {
        return Some(found);
    }
    find_dll_in_redist_arch(redist_root, dll_name)
}

fn collect_vs_redist_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Some(base) = env::var_os(env_key).map(PathBuf::from) else {
            continue;
        };
        let vs_root = base.join("Microsoft Visual Studio");
        for year_dir in subdirs(&vs_root) {
            for edition_dir in subdirs(&year_dir) {
                let msvc_redist = edition_dir.join("VC").join("Redist").join("MSVC");
                let mut ver_dirs = subdirs(&msvc_redist);
                ver_dirs.sort_by(|a, b| {
                    let va = parse_version_parts(
                        a.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                    );
                    let vb = parse_version_parts(
                        b.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                    );
                    vb.cmp(&va).then_with(|| b.cmp(a))
                });
                roots.extend(ver_dirs);
            }
        }
    }
    roots
}

fn find_dll_in_system_dir(target_arch: &str, dll_name: &str) -> Option<PathBuf> {
    let sys_root = env::var_os("SystemRoot")
        .or_else(|| env::var_os("WINDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));

    let host_matches = (cfg!(target_arch = "x86_64") && target_arch == "x86_64")
        || (cfg!(target_arch = "x86") && target_arch == "x86")
        || (cfg!(target_arch = "aarch64") && target_arch == "aarch64");

    let cand = if host_matches {
        sys_root.join("System32").join(dll_name)
    } else if cfg!(target_arch = "x86_64") && target_arch == "x86" {
        sys_root.join("SysWOW64").join(dll_name)
    } else {
        return None;
    };

    cand.is_file().then_some(cand)
}

fn find_vc_dll(manifest_dir: &Path, target_arch: &str, dll_name: &str) -> Option<PathBuf> {
    let local = manifest_dir.join("vc_dlls").join(dll_name);
    if local.is_file() {
        return Some(local);
    }

    let arch_subdir = vc_arch_dir(target_arch);
    if let Some(redist_dir) = env::var_os("VCToolsRedistDir").map(PathBuf::from) {
        if let Some(found) = find_dll_in_redist_root(&redist_dir, arch_subdir, dll_name) {
            return Some(found);
        }
    }

    for vs_redist in collect_vs_redist_roots() {
        if let Some(found) = find_dll_in_redist_root(&vs_redist, arch_subdir, dll_name) {
            return Some(found);
        }
    }

    find_dll_in_system_dir(target_arch, dll_name)
}

fn stage_windows_vc_dlls() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vc_dlls");
    println!("cargo:rerun-if-env-changed=VCToolsRedistDir");

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_string());

    for dll_name in VC_DLL_NAMES {
        println!("cargo:rerun-if-changed=vc_dlls/{dll_name}");
        let src = find_vc_dll(&manifest_dir, &target_arch, dll_name).unwrap_or_else(|| {
            panic!(
                "Could not locate required Visual C++ redistributable DLL '{dll_name}' for {target_arch}. \
                 Checked src-tauri/vc_dlls, VCToolsRedistDir, Visual Studio VC\\Redist\\MSVC, and Windows System32."
            );
        });
        let dst = out_dir.join(dll_name);
        let unchanged = fs::read(&dst)
            .ok()
            .zip(fs::read(&src).ok())
            .map(|(a, b)| a == b)
            .unwrap_or(false);
        if !unchanged {
            fs::copy(&src, &dst).unwrap_or_else(|e| {
                panic!(
                    "Failed to copy {} to {}: {}",
                    src.display(),
                    dst.display(),
                    e
                )
            });
        }
    }
}

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        stage_windows_vc_dlls();
    }
    tauri_build::build()
}
