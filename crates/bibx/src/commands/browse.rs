use std::path::PathBuf;

use super::FileArgs;

pub fn run(file: Option<PathBuf>) -> anyhow::Result<()> {
    let args = FileArgs::flag_or_env(file).unwrap_or_else(|err| err.exit());
    bibx_tui::bibliography::run(&args.target()?.path)
}
