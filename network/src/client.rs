use bevy::prelude::*;
use serde::Serialize;
use std::{io, net::TcpStream};
use thiserror::Error;

use crate::{
    network::{Connection, ToClient, ToServer},
    packet::ConnectionAttempt,
};

fn update_client(mut client: ResMut<Client>, mut commands: Commands) {
    // see if server is closed first
    let closed = client.connection.as_ref().is_some_and(|c| c.is_closed());

    if let Err(e) = client.update(&mut commands) {
        error!("Error occured when updating client: {e}");
    }

    if closed {
        warn!("lost connection to server");
        client.connection = None;
        client.authenticated = false;
    }
}

#[derive(Error, Debug)]
pub enum ClientError {
    #[error("Client is not connected to a server")]
    NotConnected,
    #[error("Failed to serialize client data: {0}")]
    Serialize(#[from] postcard::Error),
}

/// Client object that allows the game to control the client network layer.
/// Connect the `Client` to a server using [`connect()`](`Client::connect`).
/// If the server is not already listening on this address, then the connection
/// will fail.
#[derive(Resource, Default)]
pub struct Client {
    connection: Option<Connection<dyn ToClient, dyn ToServer>>,
    authenticated: bool,
}
impl Client {
    /// Create a new [`Client`].
    pub fn new() -> Self {
        Self {
            connection: None,
            authenticated: false,
        }
    }
    /// Connect the client to the server.
    pub fn connect(&mut self, address: &str) -> io::Result<()> {
        let stream = TcpStream::connect(address)?;
        let connection = Connection::new(stream)?;
        self.connection = Some(connection);
        self.authenticated = false;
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
    /// Returns if the client has a connection with a server.
    /// Note: the client may not be authenticated yet, so sent packets
    /// may be silently ignored.
    pub fn connected(&self) -> bool {
        self.connection.is_some()
    }
    /// Attempt to authenticate with a server. Provide data that the server
    /// expects and understands, preferably data that both the client and server
    /// see, such as an authentication struct.
    pub fn authenticate<T: Serialize>(&self, data: T) -> Result<(), ClientError> {
        self.send(ConnectionAttempt::new(&data)?)
    }
    /// Returns if the client has been authenticated.
    /// If true, then the server has accepted this client
    /// and will receive its packets.
    pub fn authenticated(&self) -> bool {
        self.authenticated
    }
}

/// Plugin specifically for a client.
pub struct ClientPlugin;

impl Plugin for ClientPlugin {
    fn build(&self, app: &mut bevy::app::App) {
        // client is not automatically connected; a system needs to connect the client to
        // the server
        app.init_resource::<Client>();
        app.add_systems(Update, update_client.run_if(|c: Res<Client>| c.connected()));
    }
}

pub(crate) fn process_response(In(accepted): In<bool>, mut client: ResMut<Client>) {
    if accepted {
        info!("Server accepted client");
        client.authenticated = true;
    } else {
        warn!("Server rejected client. Disconnecting from server.");
        client.connection = None;
    }
}
