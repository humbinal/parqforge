//! pqx command dispatch. Only check has a separate exit status for reported issues.
mod args;
mod encode;
mod format;
mod metadata;
mod output;
mod preview;
mod table;
mod tree;

use anyhow::Result;
use clap::{CommandFactory, Parser};
use clap_complete::Generator;
use std::{path::Path, process::ExitCode};

use args::{Cli, Command, usage};

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    match cli.command {
        Command::Completions {
            shell,
            output_dir,
            force,
        } => {
            let mut command = Cli::command().bin_name("pqx");
            command.build();
            let file = output_dir
                .filter(|dir| dir != Path::new("-"))
                .map(|dir| dir.join(shell.file_name("pqx")));
            if force && file.is_none() {
                usage(
                    "completions",
                    "--force requires an output directory, not stdout",
                );
            }
            output::write(file.as_deref(), force, |out| {
                shell.try_generate(&command, out)?;
                Ok(output::Summary::Completion)
            })
        }
        Command::Inspect {
            path,
            format,
            schema_only,
        } => output::stdout(|out| metadata::inspect(&path, format, schema_only, out)),
        Command::Check { path, max_issues } => return metadata::check(&path, max_issues),
        Command::Tree { path } => output::stdout(|out| tree::show(&path, out)),
        Command::Head {
            number,
            offset,
            options,
        } => preview::head(options, number, offset),
        Command::Tail {
            number,
            no_count,
            options,
        } => preview::tail(options, number, no_count),
        Command::Cat {
            number,
            all,
            sample,
            no_count,
            options,
        } => preview::cat(options, number, all, no_count, sample.map(|n| n.get())),
    }?;
    Ok(ExitCode::SUCCESS)
}
