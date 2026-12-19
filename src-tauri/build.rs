fn main() {
    // Declara os comandos do app para que só a janela principal (via capabilities) possa chamá-los.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "list_profiles",
            "save_profile",
            "delete_profile",
            "trust_certificate",
            "connect",
            "disconnect",
            "get_status",
            "check_environment",
        ]),
    ))
    .expect("falha no build do Tauri");
}
