use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    folio::cli::run().await
}
