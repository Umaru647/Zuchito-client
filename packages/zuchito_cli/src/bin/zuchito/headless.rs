use std::sync::Arc;

use anyhow::bail;
use zuchito_cli::ipc::{self, Incoming, Listener};
use zuchito_cli::{Command, Host, Output, Reply};
use zuchito_common::paths;
use zuchito_core::LauncherState;

use crate::{events, term};

pub async fn run(listener: Option<Listener>, command: Command) -> i32 {
    if matches!(command, Command::Recovery(_)) {
        ipc::hold();
    }
    if let Some(listener) = listener {
        ipc::listen(listener, false);
    }

    if let Command::Recovery(command) = command {
        if let Err(err) = locate().await {
            eprintln!("{} {err:#}", console::style("error:").red());
            return 1;
        }
        let (out, replies) = Output::channel();
        tokio::spawn(zuchito_cli::recover(command, out));
        return print(replies).await;
    }

    if let Command::Setup(args) = &command
        && let Err(err) = zuchito_cli::prepare_setup(args).await
    {
        eprintln!("{} {err:#}", console::style("error:").red());
        return 1;
    }

    let state = match start().await {
        Ok(state) => state,
        Err(err) => {
            eprintln!("{} {err:#}", console::style("error:").red());
            return 1;
        }
    };

    serve(Arc::clone(&state));

    let (out, replies) = Output::channel();
    tokio::spawn(zuchito_cli::run(
        Host::Headless,
        Arc::clone(&state),
        command,
        out,
    ));

    let code = print(replies).await;
    ipc::release().await;
    ipc::settle().await;
    zuchito_core::shutdown(&state).await;
    code
}

async fn print(mut replies: tokio::sync::mpsc::UnboundedReceiver<Reply>) -> i32 {
    while let Some(reply) = replies.recv().await {
        if let Reply::Exit(code) = reply {
            return code;
        }
        term::print_reply(reply);
    }
    1
}

async fn locate() -> anyhow::Result<()> {
    if !zuchito_cli::is_set_up() {
        bail!("Zuchito Client is not set up yet, run `zuchito setup` or open Zuchito Client");
    }

    let settings = zuchito_core::settings::store::load_settings(None).await;
    if let Some(dir) = settings.data_dir {
        if zuchito_core::relocate::incomplete(&dir) {
            bail!("a move of the game data folder never finished, open Zuchito Client to finish it");
        }
        paths::set_data_dir(dir);
    }
    Ok(())
}

async fn start() -> anyhow::Result<Arc<LauncherState>> {
    locate().await?;

    let (bus, receiver) = zuchito_events::EventBus::channel();
    events::spawn(receiver);

    let state = LauncherState::new(bus).await.map_err(|err| {
        anyhow::anyhow!("{err:#}, if the database is damaged try `zuchito recovery restore`")
    })?;
    zuchito_core::game::recover_sessions(&state).await;
    Ok(state)
}

fn serve(state: Arc<LauncherState>) {
    let Some(mut inbox) = ipc::take_inbox() else {
        return;
    };
    tokio::spawn(async move {
        while let Some(incoming) = inbox.recv().await {
            if let Incoming::Run(command, out) = incoming {
                if !matches!(
                    command,
                    Command::Ps
                        | Command::Stop(_)
                        | Command::Logs(_)
                        | Command::Stats { .. }
                        | Command::Info
                        | Command::Versions(_)
                        | Command::Changelog { .. }
                ) {
                    out.fail(
                        "another terminal is running a Zuchito Client command, try again once it finishes or open Zuchito Client",
                    );
                    continue;
                }
                tokio::spawn(zuchito_cli::run(
                    Host::Headless,
                    Arc::clone(&state),
                    command,
                    out,
                ));
            }
        }
    });
}
