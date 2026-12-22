fn main() {
    // Declara os comandos do app para que só a janela principal (via capabilities) possa chamá-los.
    // A janela de login SAML mostra conteúdo do gateway e não recebe nenhum.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
        "list_profiles",
        "save_profile",
        "delete_profile",
        "trust_certificate",
        "connect",
        "disconnect",
        "get_statuses",
        "open_in_vpn",
        "list_apps",
        "space_programs",
        "diagnose",
        "get_traffic",
        "saved_secrets",
        "forget_secrets",
        "check_environment",
        "get_settings",
        "save_settings",
        "export_profiles",
        "import_profiles",
        "app_version",
        "mcp_command",
        "mcp_attention",
        "mcp_ready",
        "mcp_reply",
    ])))
    .expect("falha no build do Tauri");
}
