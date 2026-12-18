//! `otfft-bench-cli`: the command line of `otfft-bench` as a console program. On Windows the app itself is a window
//! program that a shell does not wait for, so scripts and CI use this one (D78). Same arguments and exit codes.

#[path = "../cli.rs"]
mod cli;
#[path = "../clock.rs"]
mod clock;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{}", cli::USAGE);
        std::process::exit(2);
    }
    std::process::exit(cli::main(&args));
}
