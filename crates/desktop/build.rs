fn main() -> Result<(), Box<dyn std::error::Error>> {
    let style = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", style)?;

    println!("cargo::rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS")? == "windows" {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/icon.ico")
            .set("ProductName", "farhand")
            .set("FileDescription", "farhand")
            .set_manifest(include_str!("assets/farhand.manifest"));
        resource.compile()?;
    }
    Ok(())
}
