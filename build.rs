//! Build-time translation work.
//!
//! patois collects every `t()` string in this crate and in the crates that mark themselves
//! translatable, writes them to `po/tinyasr-dictate.pot`, and compiles each `po/<language>.po`
//! into a catalog that is embedded in the binary. The same catalogs are written to the phone
//! app's assets, so one set of translations covers both.
//!
//! This never fails the build. If the gettext tools are missing, the app still builds and runs
//! in English, with a Cargo warning naming the tool that was not found, rather than a build that
//! stops for a reason that has nothing to do with the code being built.

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=crates/core/src");
    println!("cargo:rerun-if-changed=po");
    println!("cargo:rerun-if-changed=android/app/src/main/assets/translations");

    let po = std::path::Path::new("po");
    if let Err(error) = std::fs::create_dir_all(po) {
        println!("cargo:warning=could not create po/: {error}");
    }

    match patois_build::gen_pot(".", po, "tinyasr-dictate") {
        Ok(()) => {}
        Err(error) => println!("cargo:warning=translation template not regenerated: {error}"),
    }

    patois_build::compile_translations(po, "locale");

    // The phone reads the same catalogs as JSON from its assets, so a language added here
    // reaches Android without a second translation pass.
    if let Err(error) = patois_build::gen_android_strings(po, "android/app/src/main/assets") {
        println!("cargo:warning=android translations not written: {error}");
    }
}
