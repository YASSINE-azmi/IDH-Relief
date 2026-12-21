use clap::Parser;

fn main() -> std::process::ExitCode {
    match idh_relief::run(idh_relief::cli::Args::parse()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
