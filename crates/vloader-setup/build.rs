fn main() {
    println!("cargo:rerun-if-changed=vloader.rc");
    println!("cargo:rerun-if-changed=vloader.ico");
    let _ = embed_resource::compile("vloader.rc", embed_resource::NONE);
}
