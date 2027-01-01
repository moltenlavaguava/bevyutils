use bevy::prelude::*;
use std::{io, net::TcpStream};
use thiserror::Error;

use bevy::{
    app::{Plugin, PluginGroup, PluginGroupBuilder, Startup},
    camera::Camera2d,
    ecs::{resource::Resource, system::Commands},
    state::{app::AppExtStates, state::States},
};

use crate::network::{Connection, ToClient, ToServer};

/// Add the client plugins to make the app a client
pub struct ClientPlugins;

impl PluginGroup for ClientPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(ClientPlugin)
    }
}

fn update_client(client: Res<Client>, mut commands: Commands) {
    if let Err(e) = client.update(&mut commands) {
        error!("Error occured when updating client: {e}");
    }
}

/// Manages the overall state of the game
#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum GameState {
    /// The landing main menu screen
    #[default]
    MainMenu,
}

#[derive(Error, Debug)]
pub enum ClientError {
    #[error("Client is not connected to a server")]
    NotConnected,
}

/// Client object that allows the game to control the client network layer.
/// Connect the `Client` to a server using [`connect()`](`Client::connect`).
/// If the server is not already listening on this address, then the connection
/// will fail.
#[derive(Resource, Default)]
pub struct Client {
    connection: Option<Connection<dyn ToClient, dyn ToServer>>,
}
impl Client {
    /// Create a new [`Client`].
    pub fn new() -> Self {
        Self { connection: None }
    }
    /// Connect the client to the server.
    pub fn connect(&mut self, address: &str) -> io::Result<()> {
        let stream = TcpStream::connect(address)?;
        let connection = Connection::new(stream)?;
        self.connection = Some(connection);
        info!("Connected to server");
        Ok(())
    }
    /// Send a packet to the server with an open connection. Accepts any packet
    /// that implements [`ToServer`].
    pub fn send(&self, packet: impl ToServer + 'static) -> Result<(), ClientError> {
        let Some(connection) = &self.connection else {
            return Err(ClientError::NotConnected);
        };
        connection.send(Box::new(packet));
        Ok(())
    }
    /// Handle any incoming packets from the server to this client.
    /// Gives each packet access to [`Commands`] so each packet can
    /// spawn a system to handle its behavior if it sees fit.
    pub fn update(&self, commands: &mut Commands) -> Result<(), ClientError> {
        let Some(connection) = &self.connection else {
            return Err(ClientError::NotConnected);
        };
        let packets: Vec<_> = connection.receive().collect();
        for packet in packets {
            info!("Received packet: {packet:?}");
            packet.handle(commands);
        }
        Ok(())
    }
    pub fn connected(&self) -> bool {
        self.connection.is_some()
    }
}

/// Plugin specifically for a client.
struct ClientPlugin;

impl Plugin for ClientPlugin {
    fn build(&self, app: &mut bevy::app::App) {
        // client is not automatically connected; a system needs to connect the client to
        // the server
        app.init_resource::<Client>();
        app.init_state::<GameState>()
            .add_systems(Startup, client_startup);
        app.add_systems(Update, update_client.run_if(|c: Res<Client>| c.connected()));
    }
}

fn client_startup(mut cmds: Commands) {
    cmds.spawn(Camera2d);
}
