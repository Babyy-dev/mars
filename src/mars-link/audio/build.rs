const NODE_SOURCE: &str = "node/node.c";
const LIBRARIES: [&str; 2] = ["libpipewire-0.3", "opus"];

fn main() {
    println!("cargo::rerun-if-changed={NODE_SOURCE}");
    if std::env::var_os("CARGO_FEATURE_LAPTOP").is_none() {
        return;
    }
    let mut build = cc::Build::new();
    for library in LIBRARIES {
        let found = pkg_config::Config::new()
            .probe(library)
            .unwrap_or_else(|error| panic!("{library} is needed to build the audio node: {error}"));
        build.includes(&found.include_paths);
    }
    build
        .file(NODE_SOURCE)
        .flag("-std=gnu11")
        .warnings(true)
        .extra_warnings(true)
        .warnings_into_errors(true)
        .compile("mars_link_audio_node");
}
