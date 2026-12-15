//! Linux and BSD: `org.freedesktop.Notifications` on the session bus.
//!
//! One thread makes the calls in the order they were queued and follows the server's signals,
//! so callers never wait for the bus. It ends when the `Backend` is dropped or the connection to
//! the bus is lost; calls after that fail.

use std::collections::HashMap;
use std::pin::pin;
use std::sync::Arc;

use async_channel::Sender;
use futures_lite::{StreamExt, stream};
use zbus::fdo::DBusProxy;
use zbus::message::Message;
use zbus::names::BusName;
use zbus::proxy::{Builder, CacheProperties};
use zbus::zvariant::Value;
use zbus::{Connection, Proxy};

use crate::freedesktop::{self, DEFAULT_ACTION, PATH, SERVICE, Shown};
use crate::shared::Shared;
use crate::{Error, Notification};

pub(crate) struct Backend {
    commands: Sender<Command>,
}

/// What callers queue for the thread.
enum Command {
    Send(String, Notification),
    Remove(String),
    Clear,
}

/// What the thread waits for.
enum Input {
    Command(Command),
    /// Every sender is gone.
    Stop,
    Signal(Message),
    /// Another connection, or none, now owns the notification service.
    OwnerChanged,
}

fn unavailable(context: &str, error: impl std::fmt::Display) -> Error {
    Error::Unavailable(format!("{context}: {error}"))
}

fn bus(error: impl std::fmt::Display) -> Error {
    unavailable("cannot connect to the session bus", error)
}

impl Backend {
    pub(crate) fn new(app_name: &str, shared: Arc<Shared>) -> Result<Backend, Error> {
        let (proxy, signals, owners) = zbus::block_on(connect())?;
        let (commands, queue) = async_channel::unbounded();
        let mut server = Server {
            proxy,
            app_name: app_name.to_owned(),
            shared,
            markup: None,
            shown: Shown::default(),
        };
        std::thread::Builder::new()
            .name("cpui-notify".into())
            .spawn(move || {
                let commands = queue.map(Input::Command).chain(stream::once(Input::Stop));
                let signals = signals.map(Input::Signal);
                let owners = owners.map(|_| Input::OwnerChanged);
                // Signals first, so that a stream of calls cannot hold back clicks.
                zbus::block_on(server.run(signals.or(owners).or(commands)));
            })
            .map_err(|error| unavailable("cannot start the notification thread", error))?;
        Ok(Backend { commands })
    }

    fn queue(&self, command: Command) -> Result<(), Error> {
        self.commands
            .try_send(command)
            .map_err(|_| Error::Unavailable("the session bus connection was lost".into()))
    }

    pub(crate) fn send(&self, key: String, notification: Notification) -> Result<(), Error> {
        self.queue(Command::Send(key, notification))
    }

    pub(crate) fn remove(&self, key: &str) {
        let _ = self.queue(Command::Remove(key.to_owned()));
    }

    pub(crate) fn clear(&self) {
        let _ = self.queue(Command::Clear);
    }

    /// Linux has no permission to ask for.
    pub(crate) fn request_permission(&self) {}
}

/// Connects to the server and follows its signals, so that no click is missed once `new`
/// returns.
async fn connect() -> Result<
    (
        Proxy<'static>,
        zbus::proxy::SignalStream<'static>,
        zbus::proxy::OwnerChangedStream<'static>,
    ),
    Error,
> {
    let connection = Connection::session().await.map_err(bus)?;
    // Without a running or startable server, every `Notify` would fail later instead.
    let dbus = DBusProxy::new(&connection).await.map_err(bus)?;
    let service = BusName::try_from(SERVICE).map_err(bus)?;
    let running = dbus.name_has_owner(service).await.map_err(bus)?;
    let startable = running
        || (dbus.list_activatable_names().await.map_err(bus)?)
            .iter()
            .any(|name| name.as_str() == SERVICE);
    if !startable {
        return Err(Error::Unavailable(
            "no notification server on the session bus".into(),
        ));
    }
    let proxy = Builder::<Proxy<'static>>::new(&connection)
        .destination(SERVICE)
        .and_then(|builder| builder.path(PATH))
        .and_then(|builder| builder.interface(SERVICE))
        .map_err(bus)?
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .map_err(bus)?;
    // Only the signals of the service's current owner arrive.
    let signals = proxy.receive_all_signals().await.map_err(bus)?;
    let owners = proxy.receive_owner_changed().await.map_err(bus)?;
    Ok((proxy, signals, owners))
}

/// The thread's state.
struct Server {
    proxy: Proxy<'static>,
    app_name: String,
    shared: Arc<Shared>,
    /// Whether the server interprets markup in the body; `None` until asked.
    markup: Option<bool>,
    shown: Shown,
}

impl Server {
    async fn run(&mut self, inputs: impl stream::Stream<Item = Input>) {
        let mut inputs = pin!(inputs);
        while let Some(input) = inputs.next().await {
            let result = match input {
                Input::Command(command) => self.apply(command).await,
                Input::Stop => return,
                Input::Signal(message) => {
                    self.signal(&message);
                    Ok(())
                }
                Input::OwnerChanged => {
                    self.shown.forget();
                    self.markup = None;
                    Ok(())
                }
            };
            // The server's own errors leave the connection usable.
            if let Err(zbus::Error::InputOutput(_)) = result {
                return;
            }
        }
    }

    async fn apply(&mut self, command: Command) -> zbus::Result<()> {
        match command {
            Command::Send(key, notification) => self.notify(key, &notification).await,
            Command::Remove(key) => match self.shown.remove(&key) {
                Some(id) => self.close(id).await,
                None => Ok(()),
            },
            Command::Clear => {
                for id in self.shown.clear() {
                    self.close(id).await?;
                }
                Ok(())
            }
        }
    }

    /// `Notify`: application name, replaced id, icon, summary, body, actions, hints and timeout.
    async fn notify(&mut self, key: String, notification: &Notification) -> zbus::Result<()> {
        let markup = self.markup().await?;
        let mut hints = HashMap::new();
        if notification.silent {
            hints.insert("suppress-sound", Value::from(true));
        }
        let call = (
            freedesktop::prepare(&self.app_name, false),
            self.shown.replaces(&key),
            "",
            freedesktop::prepare(&notification.title, false),
            freedesktop::prepare(notification.body.as_deref().unwrap_or(""), markup),
            [DEFAULT_ACTION, ""].as_slice(),
            hints,
            // The server's default timeout.
            -1i32,
        );
        match self.proxy.call::<_, _, u32>("Notify", &call).await {
            Ok(id) => self.shown.insert(key, id),
            // The key is shown no more: the server may have dropped what it showed.
            Err(error) => {
                self.shown.remove(&key);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Whether to escape markup, asking the server the first time.
    async fn markup(&mut self) -> zbus::Result<bool> {
        if let Some(markup) = self.markup {
            return Ok(markup);
        }
        let markup = match self.proxy.call::<_, _, Vec<String>>("GetCapabilities", &()).await {
            Ok(capabilities) => capabilities.iter().any(|c| c == "body-markup"),
            Err(error @ zbus::Error::InputOutput(_)) => return Err(error),
            // Escaping would show the entities as text; a server that cannot say shows plain text.
            Err(_) => false,
        };
        self.markup = Some(markup);
        Ok(markup)
    }

    /// `CloseNotification`, without waiting: closed or not, the key is forgotten.
    async fn close(&self, id: u32) -> zbus::Result<()> {
        self.proxy.call_noreply("CloseNotification", &(id,)).await
    }

    fn signal(&mut self, message: &Message) {
        let header = message.header();
        let Some(member) = header.member() else {
            return;
        };
        let body = message.body();
        match member.as_str() {
            "ActionInvoked" => {
                if let Ok((id, action)) = body.deserialize::<(u32, &str)>()
                    && let Some(key) = self.shown.clicked(id, action)
                {
                    self.shared.click(key.to_owned());
                }
            }
            "NotificationClosed" => {
                if let Ok((id, _reason)) = body.deserialize::<(u32, u32)>() {
                    self.shown.closed(id);
                }
            }
            _ => {}
        }
    }
}
