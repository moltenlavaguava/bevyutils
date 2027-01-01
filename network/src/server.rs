use bevy::prelude::*;
use std::net::TcpListener;
use thiserror::Error;

use bevy::{
    app::{PluginGroup, PluginGroupBuilder},
    platform::collections::HashMap,
    tasks::futures_lite::io,
};

use crate::network::{Connection, ToClient, ToServer};

/// Add the server plugins for the app to become a server.
pub struct ServerPlugins;

impl PluginGroup for ServerPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            // these plugins are recommended for the server but are not required
            // .add_group(MinimalPlugins)
            // .add(LogPlugin::default())
            .add(ServerPlugin)
    }
}

/// Plugin that marks this app as being a server.
pub struct ServerPlugin;

impl Plugin for ServerPlugin {
    fn build(&self, app: &mut App) {
        // add an empty , unbound server
        app.init_resource::<Server>();
        // update the server only if it is connected to an address
        app.add_systems(Update, update_server.run_if(|s: Res<Server>| s.bound()));
    }
}

/// Represents some error the server encountered.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error("Server is not currently bound to an address")]
    NotBound,
}

/// Update the server object, taking care of new connections, removing
/// dead ones, and handling incoming packets.
fn update_server(mut server: ResMut<Server>) {
    if let Err(e) = server.update() {
        error!("Error occured when updating server: {e}");
    }
}

/// Represents the server. Receives new connections, removes dead ones,
/// and handles incoming packets, sending them out again if needed.
#[derive(Debug, Resource, Default)]
pub struct Server {
    listener: Option<TcpListener>,
    connections: HashMap<u64, Connection<dyn ToServer, dyn ToClient>>,
    next_id: u64,
}

impl Server {
    /// Create a new [`Server`]. This does nothing until the server
    /// is bound to an address.
    pub fn new() -> Self {
        Self {
            listener: None,
            connections: HashMap::new(),
            next_id: 0,
        }
    }
    /// Bind this server to the given address.
    pub fn bind(&mut self, address: &str) -> io::Result<()> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        self.listener = Some(listener);
        Ok(())
    }
    /// Update this server. Receive new connections, remove dead ones,
    /// and handle incoming packets.
    pub fn update(&mut self) -> io::Result<()> {
        // make sure the server is actually bound
        let Some(listener) = &self.listener else {
            return Err(io::Error::other(ServerError::NotBound));
        };
        // take in new clients
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false)?;
                    self.connections
                        .insert(self.next_id, Connection::new(stream)?);
                    info!("Connected to client with id {}", self.next_id);
                    self.next_id += 1;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }

        // handle packets and drop dead connections
        let mut received = Vec::new();
        self.connections.retain(|&id, connection| {
            let closed = connection.is_closed();
            received.extend(connection.receive().map(|packet| (id, packet)));
            !closed
        });

        for (sender, packet) in received {
            // Each packet is responsible for sending out information to other clients as it sees fit
            // to do this, it can use the send() method
            info!("Received packet {packet:?} @ server. handling..");
            packet.handle(self, sender)
        }

        Ok(())
    }
    /// Send a packet to the client with id `target`.
    pub fn send(&self, target: u64, packet: impl ToClient + 'static) {
        if let Some(connection) = self.connections.get(&target) {
            connection.send(Box::new(packet))
        }
    }
    /// Returns if the server is currently bound to an address.
    pub fn bound(&self) -> bool {
        self.listener.is_some()
    }
}
