#[cfg(feature = "development")]
mod development;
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

    #[cfg(feature = "development")]
    #[arg(
        long,
        global = true,
        value_name = "DIR",
        help = "Checkout whose parser and rules the delivery checks use [config: delivery.tooling, env: APERTURE_DELIVERY_TOOLING]"
    )]
    delivery_tooling: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(subcommand, about = "Run the local stack and the delivery tools")]
    Dev(Dev),
}

#[derive(Debug, Subcommand)]
enum Dev {
    #[command(flatten)]
    Stack(StackCommand),
    #[cfg(feature = "development")]
    #[command(subcommand, about = "Create, check and lock specs")]
    Spec(development::Spec),
    #[cfg(feature = "development")]
    #[command(
        subcommand,
        about = "Start a role's session and check commits against the roles"
    )]
    Role(development::Role),
    #[cfg(feature = "development")]
    #[command(
        subcommand,
        about = "Merge the check reports into a scorecard and a review packet"
    )]
    Verify(development::Verify),
    #[cfg(feature = "development")]
    #[command(about = "Check that the tools the delivery checks need are installed and running")]
    Doctor,
    #[cfg(feature = "development")]
    #[command(hide = true, name = "_ci-red-select")]
    CiRedSelect {
        #[arg(long, value_name = "REF")]
        base: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum StackCommand {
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
    #[cfg(feature = "development")]
    if let Some(tooling) = cli.delivery_tooling {
        flags.push(("delivery.tooling", tooling));
    }
    let settings = match settings::load(flags, env, file.as_deref()) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("aperture: {error}");
            return ExitCode::from(2);
        }
    };

    let Command::Dev(command) = cli.command;
    match command {
        Dev::Stack(command) => stack_command(command, &settings),
        #[cfg(feature = "development")]
        Dev::Spec(command) => development::run(
            development::Command::Spec(command),
            &settings.delivery.tooling,
        ),
        #[cfg(feature = "development")]
        Dev::Role(command) => development::run(
            development::Command::Role(command),
            &settings.delivery.tooling,
        ),
        #[cfg(feature = "development")]
        Dev::Verify(command) => development::run(
            development::Command::Verify(command),
            &settings.delivery.tooling,
        ),
        #[cfg(feature = "development")]
        Dev::Doctor => development::run(development::Command::Doctor, &settings.delivery.tooling),
        #[cfg(feature = "development")]
        Dev::CiRedSelect { base } => development::run(
            development::Command::CiRedSelect { base },
            &settings.delivery.tooling,
        ),
    }
}

fn stack_command(command: StackCommand, settings: &settings::Settings) -> ExitCode {
    let result = std::env::current_dir()
        .map_err(|error| stack::StackError(format!("cannot read the current directory: {error}")))
        .and_then(|cwd| stack::find_root(&cwd))
        .and_then(|root| {
            let stack = Stack::new(
                root,
                settings.edge.port,
                settings.log.level >= LogLevel::Debug,
            );
            run(&stack, command)
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("aperture: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(stack: &Stack, command: StackCommand) -> Result<(), stack::StackError> {
    match command {
        StackCommand::Up => stack.up(),
        StackCommand::Down => stack.down(),
        StackCommand::Logs { service, follow } => stack.logs(service.name(), follow),
        StackCommand::Status => {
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
