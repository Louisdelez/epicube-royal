// Sur macOS, le chargeur Vulkan (libvulkan.dylib, fourni avec MoltenVK par Homebrew
// ou le SDK LunarG) n'est pas dans les chemins de recherche par défaut d'un binaire
// lancé directement : on ajoute ses emplacements habituels au rpath.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for dir in ["/usr/local/lib", "/opt/homebrew/lib"] {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
        }
    }
}
