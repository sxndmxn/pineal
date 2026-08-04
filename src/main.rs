#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::exit,
    reason = "the CLI writes requested data to stdout and diagnostics to stderr"
)]

use circadian_plus::config::{expand_path, Config};
use circadian_plus::daemon;
use circadian_plus::protocol::{self, ControlRequest};
use circadian_plus::scheduler::{DisplayState, ScheduleSnapshot, Scheduler};
use circadian_plus::status::Status;
use circadian_plus::DdcutilDriver;
use clap::{Parser, Subcommand};
use std::error::Error;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(version, about = "Solar-aware monitor light control through ddcutil")]
struct Args {
    #[command(subcommand)]
    command: Option<Command>,

    #[arg(short, long, global = true)]
    config: Option<PathBuf>,

    #[arg(long, global = true)]
    json: bool,

    #[arg(short, long, global = true, conflicts_with = "quiet")]
    verbose: bool,

    #[arg(short, long, global = true, conflicts_with = "verbose")]
    quiet: bool,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Run the solar controller.
    Daemon,
    /// Calculate the current automatic state without changing the display.
    Preview,
    /// Print the state last applied by the daemon.
    Now,
    /// Print complete daemon and solar status.
    Status,
    /// Hold manual brightness, green, and blue values until `resume`.
    Set {
        brightness: u16,
        green: u16,
        blue: u16,
    },
    /// Hold the configured daylight levels until `resume`.
    Day,
    /// Hold the configured nighttime levels until `resume`.
    Night,
    /// Freeze the currently applied state.
    Pause,
    /// Clear manual/paused state and resume the solar schedule.
    Resume,
    /// Print the validated effective configuration.
    Config,
}

fn main() {
    let args = Args::parse();
    init_logging(&args);
    if let Err(error) = run(args) {
        eprintln!("circadian-plus: {error}");
        std::process::exit(1);
    }
}

fn run(args: Args) -> Result<(), Box<dyn Error>> {
    let (config, path) = Config::load_discovered(args.config.as_deref())?;
    match args.command.unwrap_or(Command::Daemon) {
        Command::Daemon => daemon::run(
            &config,
            DdcutilDriver::new("ddcutil", config.monitor.display),
        )?,
        Command::Preview => {
            let snapshot = Scheduler::new(config)?.snapshot(chrono::Local::now())?;
            print_preview(&snapshot, args.json)?;
        }
        Command::Now => {
            let status = daemon_request(&config, ControlRequest::Status)?;
            if let Some(error) = status.last_error {
                return Err(format!("display state is stale: {error}").into());
            }
            let applied = status
                .applied
                .ok_or("daemon has not successfully applied a display state")?;
            if args.json {
                println!("{}", serde_json::to_string(&applied)?);
            } else {
                println!("{applied}");
            }
        }
        Command::Status => {
            let status = daemon_request(&config, ControlRequest::Status)?;
            print_status(&status, args.json)?;
        }
        Command::Set {
            brightness,
            green,
            blue,
        } => {
            let status = daemon_request(
                &config,
                ControlRequest::Set(DisplayState {
                    brightness,
                    green,
                    blue,
                }),
            )?;
            print_status(&status, args.json)?;
        }
        Command::Day => {
            let status = daemon_request(&config, ControlRequest::Day)?;
            print_status(&status, args.json)?;
        }
        Command::Night => {
            let status = daemon_request(&config, ControlRequest::Night)?;
            print_status(&status, args.json)?;
        }
        Command::Pause => {
            let status = daemon_request(&config, ControlRequest::Pause)?;
            print_status(&status, args.json)?;
        }
        Command::Resume => {
            let status = daemon_request(&config, ControlRequest::Resume)?;
            print_status(&status, args.json)?;
        }
        Command::Config => {
            if args.json {
                println!("{}", serde_json::to_string_pretty(&config)?);
            } else {
                println!("# {}\n{}", path.display(), toml::to_string_pretty(&config)?);
            }
        }
    }
    Ok(())
}

fn daemon_request(config: &Config, request: ControlRequest) -> Result<Status, Box<dyn Error>> {
    let status_path = expand_path(&config.daemon.status_file)?;
    let socket = daemon::control_socket_path(&status_path);
    Ok(protocol::request(&socket, request)?)
}

fn print_preview(snapshot: &ScheduleSnapshot, json: bool) -> Result<(), Box<dyn Error>> {
    if json {
        println!("{}", serde_json::to_string_pretty(snapshot)?);
    } else {
        println!("phase={}", snapshot.phase);
        println!("desired={}", snapshot.desired);
        println!("target={}", snapshot.target);
        println!("progress={:.3}", snapshot.progress);
        print_time("sunrise", snapshot.sunrise.as_ref());
        print_time("sunset", snapshot.sunset.as_ref());
        print_time("wakeup", snapshot.wakeup.as_ref());
        print_time("bedtime", snapshot.bedtime.as_ref());
        print_time("transition_start", snapshot.transition_start.as_ref());
        print_time("transition_end", snapshot.transition_end.as_ref());
        print_time("next_transition", snapshot.next_transition.as_ref());
    }
    Ok(())
}

fn print_status(status: &Status, json: bool) -> Result<(), Box<dyn Error>> {
    if json {
        println!("{}", serde_json::to_string_pretty(status)?);
        return Ok(());
    }
    println!("mode={}", status.mode);
    println!("phase={}", status.phase);
    println!("desired={}", status.desired);
    println!(
        "applied={}",
        status
            .applied
            .map_or_else(|| "unknown".to_string(), |state| state.to_string())
    );
    println!("target={}", status.target);
    println!("progress={:.3}", status.progress);
    println!("override={}", status.override_mode);
    print_time("sunrise", status.sunrise.as_ref());
    print_time("sunset", status.sunset.as_ref());
    print_time("wakeup", status.wakeup.as_ref());
    print_time("bedtime", status.bedtime.as_ref());
    print_time("transition_start", status.transition_start.as_ref());
    print_time("transition_end", status.transition_end.as_ref());
    print_time("next_transition", status.next_transition.as_ref());
    println!("updated_at={}", status.updated_at.to_rfc3339());
    if let Some(error) = &status.last_error {
        println!("error={error}");
    }
    Ok(())
}

fn print_time(label: &str, value: Option<&chrono::DateTime<chrono::Local>>) {
    if let Some(value) = value {
        println!("{label}={}", value.to_rfc3339());
    }
}

fn init_logging(args: &Args) {
    let default = if args.quiet {
        "off"
    } else if args.verbose {
        "info"
    } else {
        "warn"
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(default)).init();
}
