//! Records when the program was built (seconds since 1970, UTC) for the About box: SOURCE_DATE_EPOCH when the build
//! sets it (reproducible builds), else the time of this build. On Windows it also embeds the program's manifest
//! (packaging/windows/braillecraft.manifest: Common Controls 6, the DPI awareness and the supported systems
//! it lists); without one wxWidgets warns at every start and the controls take the old look.
//!
//! The macros' Python (macros.rs) is the CPython 3.12 runtime bundled with the program (python-build-standalone,
//! pinned in .github/workflows/build.yml), never a Python installed on the build machine: pyo3 reads the runtime from
//! the file PYO3_CONFIG_FILE names (written beside the unpacked runtime, README "Building"), and the build fails when
//! it is not set. The runtime's folder is kept for runs from the build tree (tests), and the program finds the
//! shared library where the installers put the runtime: python/ beside the program, in the macOS bundle's Resources,
//! or under ../share/braillecraft.

fn main() {
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let epoch = std::env::var("SOURCE_DATE_EPOCH").ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    });
    println!("cargo:rustc-env=BC_BUILD_EPOCH={epoch}");

    python_runtime();

    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/windows/braillecraft.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        if let Err(e) = embed_manifest::embed_manifest_file(&manifest) {
            panic!("the Windows manifest {} could not be embedded: {e}", manifest.display());
        }
    }
}

fn python_runtime() {
    println!("cargo:rerun-if-env-changed=PYO3_CONFIG_FILE");
    let file = std::env::var("PYO3_CONFIG_FILE").unwrap_or_else(|_| {
        panic!("PYO3_CONFIG_FILE is not set: unpack the bundled CPython 3.12 runtime and write its pyo3 configuration (docs/building.md); a Python installed on this machine is never used")
    });
    println!("cargo:rerun-if-changed={file}");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("PYO3_CONFIG_FILE {file}: {e}"));
    let value = |key: &str| text.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=').map(str::trim));
    if value("implementation") != Some("CPython") || value("version") != Some("3.12") || value("shared") != Some("true") {
        panic!("PYO3_CONFIG_FILE {file} does not describe the bundled shared CPython 3.12 runtime");
    }
    let lib_dir = std::path::PathBuf::from(value("lib_dir").unwrap_or_else(|| panic!("PYO3_CONFIG_FILE {file} has no lib_dir")));
    let home = lib_dir.parent().filter(|h| h.is_dir()).unwrap_or_else(|| panic!("the Python runtime folder above {} is missing", lib_dir.display()));
    println!("cargo:rustc-env=BC_PYTHON_BUILD_HOME={}", home.display());
    let origin = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => "$ORIGIN",
        Ok("macos") => "@executable_path",
        // Windows: the installers put python312.dll beside the program; tests find it on PATH (build.yml).
        _ => return,
    };
    for dir in [format!("{origin}/python/lib"), format!("{origin}/../Resources/python/lib"), format!("{origin}/../share/braillecraft/python/lib"), lib_dir.display().to_string()] {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
    }
}
