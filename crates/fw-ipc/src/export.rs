//! Exportação dos tipos compartilhados para `packages/core/src/generated/`.
//!
//! Chamado por `cargo test`. O `scripts/check.sh` depois verifica que o
//! diretório gerado não ficou sujo: se um tipo Rust mudou e o TS não foi
//! regenerado/commitado, o diff falha (critério de aceite de M2-02).

use std::path::Path;

use ts_rs::TS;

use crate::{Message, PatchOp, Region, SlicePatch};

#[test]
fn export_typescript_bindings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let config = ts_rs::Config::new()
        .with_out_dir(root)
        .with_large_int("number")
        .with_import_extension(Some("js"));
    Message::export_all(&config).expect("export Message + dependências");
    SlicePatch::export_all(&config).expect("export SlicePatch + dependências");
    PatchOp::export_all(&config).expect("export PatchOp");
    Region::export_all(&config).expect("export Region");
}
