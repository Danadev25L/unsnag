use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let runtime = tokio::runtime::Runtime::new().expect("a computer that can start threads");
    let code = runtime.block_on(unsnag::cli::main(args));
    // Whatever still waits, such as for a key to be pressed, must not hold the program.
    runtime.shutdown_timeout(Duration::from_secs(1));
    code.into()
}
