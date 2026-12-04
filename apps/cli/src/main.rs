mod settings;
mod stack;

use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};

use crate::settings::LogLevel;
use crate::stack::Stack;

#[derive(Debug, Parser)]
#[command(name = "aperture", version, about = "Run and inspect Aperture")]
struct Cli {
    #[arg(
        long,
        global = true,
        value_name = "PORT",
        help = "Port the edge listens on [config: edge.port, env: APERTURE_EDGE_PORT]"
    )]
    edge_port: Option<u16>,

    #[arg(
        long,
        global = true,
        value_name = "LEVEL",
        help = "error, warn, info or debug [config: log.level, env: APERTURE_LOG_LEVEL]"
    )]
    log_level: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(subcommand, about = "Run the local stack")]
    Dev(Dev),
}

#[derive(Debug, Subcommand)]
enum Dev {
    #[command(about = "Build the images and start every container, waiting until all are healthy")]
    Up,
    #[command(about = "Stop the local stack and remove its containers")]
    Down,
    #[command(about = "Show the health of every container")]
    Status,
    #[command(about = "Show the logs of one container")]
    Logs {
        service: Service,
        #[arg(short, long, help = "Keep printing new lines")]
        follow: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Service {
    Postgres,
    Traefik,
    CoreApi,
    Web,
}

impl Service {
    fn name(self) -> &'static str {
        match self {
            Self::Postgres => "postgres",
            Self::Traefik => "traefik",
            Self::CoreApi => "core-api",
            Self::Web => "web",
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let env: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .collect();
    let file = settings::config_file(&env);
    let mut flags = Vec::new();
    if let Some(port) = cli.edge_port {
        flags.push(("edge.port", port.to_string()));
    }
    if let Some(level) = cli.log_level {
        flags.push(("log.level", level));
    }
    let settings = match settings::load(flags, env, file.as_deref()) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("aperture: {error}");
            return ExitCode::from(2);
        }
    };

    let result = std::env::current_dir()
        .map_err(|error| stack::StackError(format!("cannot read the current directory: {error}")))
        .and_then(|cwd| stack::find_root(&cwd))
        .and_then(|root| {
            let stack = Stack::new(
                root,
                settings.edge.port,
                settings.log.level >= LogLevel::Debug,
            );
            run(&stack, cli.command)
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("aperture: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(stack: &Stack, command: Command) -> Result<(), stack::StackError> {
    match command {
        Command::Dev(Dev::Up) => stack.up(),
        Command::Dev(Dev::Down) => stack.down(),
        Command::Dev(Dev::Logs { service, follow }) => stack.logs(service.name(), follow),
        Command::Dev(Dev::Status) => {
            let statuses = stack.status()?;
            let width = statuses
                .iter()
                .map(|status| status.service.len())
                .max()
                .unwrap_or(0)
                .max("SERVICE".len());
            println!("{:<width$}  STATUS", "SERVICE");
            for status in statuses {
                println!("{:<width$}  {}", status.service, status.status);
            }
            Ok(())
        }
    }
}
