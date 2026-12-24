fn main() {
    println!("cargo:rustc-link-arg=-Wl,-z,pack-relative-relocs");
}
