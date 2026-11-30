use std::path::PathBuf;

use super::FileArgs;

pub fn run(file: Option<PathBuf>) -> anyhow::Result<()> {
    let file = file.or_else(|| std::env::var_os("BIBX_FILE").map(PathBuf::from));
    anyhow::ensure!(
        file.as_ref()
            .is_none_or(|path| !path.as_os_str().is_empty()),
        "BIBX_FILE is empty"
    );
    bibx_tui::run(&FileArgs { file }.target()?.path)
}
