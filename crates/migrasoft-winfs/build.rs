fn main() {
    // The snapshot requester is C++ because Windows offers snapshots only through COM interfaces.
    let requester = "vss/requester.cpp";
    println!("cargo:rerun-if-changed={requester}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var_os("CARGO_FEATURE_VSS_PRODUCTION").is_none()
    {
        return;
    }
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .flag_if_supported("/EHsc")
        .warnings(false)
        .file(requester)
        .compile("migrasoft_vss_requester");
    for library in ["vssapi", "ole32", "oleaut32", "uuid", "advapi32"] {
        println!("cargo:rustc-link-lib={library}");
    }
}
