use std::path::PathBuf;

use clap::{Parser, Subcommand};
use commands::{fetch_idl_history, reconstruct_older_versions};
use env_logger::Env;
use solana_pubkey::Pubkey;

mod commands;
mod core;

#[derive(Parser, Debug)]
#[command(name = "gg-program-resurrect", about = "Resurrect Solana programs")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Reconstruct and store historical program binaries for slots >= start.
    Resurrect {
        /// Program to reconstruct
        #[clap(short, long)]
        program: Pubkey,

        /// Minimum slot (inclusive) to include.
        #[clap(short, long)]
        slot: u64,

        /// Base output directory for historical binaries.
        #[arg(long, default_value = "historical")]
        output_dir: PathBuf,

        /// Max number of concurrent reconstruction tasks
        #[arg(long, default_value_t = 8)]
        concurrency: usize,

        /// Global max requests per second (shared across all tasks)
        #[arg(long, default_value_t = 10)]
        max_rps: u32,
    },

    /// Fetch and store historical IDL versions for slots >= start.
    IdlHistory {
        /// Program to fetch IDL history for
        #[clap(short, long)]
        program: Pubkey,

        /// Minimum slot (inclusive) to include.
        #[clap(short, long)]
        slot: u64,

        /// Base output directory for historical IDLs.
        #[arg(long, default_value = "historical-idl")]
        output_dir: PathBuf,

        /// Global max requests per second (shared across all tasks)
        #[arg(long, default_value_t = 10)]
        max_rps: u32,
    },
}

#[tokio::main]
async fn main() -> eyre::Result<()> {
    env_logger::Builder::from_env(Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();
    match cli.command {
        Command::Resurrect { program, slot, output_dir, concurrency, max_rps } => {
            reconstruct_older_versions(&program, slot, &output_dir, concurrency, max_rps).await?
        }
        Command::IdlHistory { program, slot, output_dir, max_rps } => {
            fetch_idl_history(&program, slot, &output_dir, max_rps).await?
        }
    }

    Ok(())
}
