use super::FileArgs;

pub fn run(args: FileArgs) -> anyhow::Result<()> {
    bibx_tui::run(&args.target()?.path)
}
