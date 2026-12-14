fn main() {
    let requester = "../../labs/vss/requester.cpp";
    println!("cargo:rerun-if-changed={requester}");
    println!("cargo:rerun-if-changed=../../labs/vss/production_requester.inc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var_os("CARGO_FEATURE_VSS_PRODUCTION").is_none()
    {
        return;
    }
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .define("MIGRASOFT_PRODUCTION_VSS", None)
        .flag_if_supported("/EHsc")
        .warnings(false)
        .file(requester)
        .compile("migrasoft_vss_requester");
    for library in ["vssapi", "ole32", "oleaut32", "uuid", "advapi32"] {
        println!("cargo:rustc-link-lib={library}");
    }
}
