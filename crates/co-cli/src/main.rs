//! `causaloptim2`: command line interface (e.g. `causaloptim2 solve problem.cobound --format latex`).
//!
//! Only `--version` and `--help` exist so far; subcommands arrive with card E5.

use clap::Command;

/// Builds the top-level command definition.
fn cli() -> Command {
    Command::new("causaloptim2")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Tight symbolic bounds on causal effects")
}

fn main() {
    cli().get_matches();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_flag_reports_package_version() {
        let err = cli()
            .try_get_matches_from(["causaloptim2", "--version"])
            .unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayVersion);
        assert_eq!(err.to_string().trim(), "causaloptim2 0.1.0");
    }
}
