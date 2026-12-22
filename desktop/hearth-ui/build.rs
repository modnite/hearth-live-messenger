fn main() {
    slint_build::compile_with_config(
        "../hearth-app/ui/app.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .unwrap();
}
