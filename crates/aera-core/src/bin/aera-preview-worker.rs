fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    match aera_core::media::dispatch_worker(mode.as_deref(), args) {
        Some(code) => std::process::ExitCode::from(code as u8),
        None => {
            eprintln!("This executable is launched by Aera's preview decoder.");
            std::process::ExitCode::from(2)
        }
    }
}
