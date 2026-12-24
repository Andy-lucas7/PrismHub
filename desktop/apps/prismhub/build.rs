//! Ícone, gato da bandeja e nome bonito no Gerenciador de Tarefas (recursos de versão).
fn main() {
    println!("cargo:rerun-if-changed=prismhub.rc");
    println!("cargo:rerun-if-changed=assets/icons");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Sem os recursos o Windows mostraria "PrismHub.exe" como nome do processo: falhar o build.
        embed_resource::compile("prismhub.rc", embed_resource::NONE).manifest_required().unwrap();
    }
}
