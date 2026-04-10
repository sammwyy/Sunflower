// Entry point for the `sunflower` command-line decompiler tool.

mod options;
mod runner;

use anyhow::Result;
use options::CliOptions;

fn main() -> Result<()> {
    let opts = CliOptions::parse_args(std::env::args().collect())?;
    runner::run(opts)
}
