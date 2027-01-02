use bevy::{ecs::system::SystemId, platform::collections::HashSet, prelude::*};
use serde::de::DeserializeOwned;
use std::{marker::PhantomData, net::TcpListener};
use thiserror::Error;

use bevy::{platform::collections::HashMap, tasks::futures_lite::io};

use crate::{
    network::{Connection, ToClient, ToServer},
    packet::{ConnectionAttempt, ConnectionResponse},
};

/// Plugin that marks this app as being a server.
/// It is recommended to add MinimalPlugins and LogPlugin
/// to the server, but not required.
pub struct ServerPlugin<T, S, M> {
    /// The system to verify connection request packets with.
    check: S,
    /// T and M are not used 'yet', but will be with the impl
    marker: PhantomData<fn() -> (T, M)>,
}

impl<T, S, M> ServerPlugin<T, S, M>
where
    T: DeserializeOwned + 'static,
    S: IntoSystem<In<T>, JoinDecision, M> + Clone + Send + Sync + 'static,
    M: 'static,
{
    pub fn new(check: S) -> Self {
        Self {
            check,
            marker: PhantomData,
        }
    }
}

impl<T, S, M> Plugin for ServerPlugin<T, S, M>
where
    T: DeserializeOwned + 'static,
    S: IntoSystem<In<T>, JoinDecision, M> + Clone + Send + Sync + 'static,
    M: 'static,
{
    fn build(&self, app: &mut App) {
        // register the systems and get ids
        // normal system that takes what the user wants
        let type_id = app.world_mut().register_system(self.check.clone());
        // wrapped system that takes the packet and maps it to what the user wants
        let check_id = app.world_mut().register_system(
            move |In(a): In<ConnectionAttempt>, world: &mut World| -> JoinDecision {
                match a.decode::<T>() {
                    Some(data) => world
                        .run_system_with(type_id, data)
                        .unwrap_or_else(|_| JoinDecision::reject()),
                    None => JoinDecision::reject(),
                }
            },
        );
        app.insert_resource(JoinCheck(check_id));
        // add an empty , unbound server
        app.init_resource::<Server>();
        // update the server only if it is connected to an address
        app.add_systems(Update, update_server.run_if(|s: Res<Server>| s.bound()));
    }
}

/// Represents the server's decision to accept a client or not.
/// Allows for any custom packet type to be returned to the client.
#[derive(Debug)]
pub struct JoinDecision {
    /// If the server accepted the client.
    accepted: bool,
    /// Optional custom return packet.
    reply: Option<Box<dyn ToClient>>,
}
impl JoinDecision {
    /// Accept the client.
    pub fn accept() -> Self {
        Self {
            accepted: true,
            reply: None,
        }
    }
    /// Reject the client.
    pub fn reject() -> Self {
        Self {
            accepted: false,
            reply: None,
        }
    }
    /// Add a response packet in addition to the join decision.
    /// Intended to be used in a builder pattern.
    pub fn with(mut self, packet: impl ToClient + 'static) -> Self {
        self.reply = Some(Box::new(packet));
        self
    }
}

/// Simple resource to hold the id of the system that is run to check a client.
#[derive(Resource)]
struct JoinCheck(SystemId<In<ConnectionAttempt>, JoinDecision>);

pub(crate) fn process_attempt(In((id, attempt)): In<(u64, ConnectionAttempt)>, world: &mut World) {
    // setup and verification
    let server = world.resource::<Server>();
    if server.accepted.contains(&id) || !server.connections.contains_key(&id) {
        return;
    }
    // get the verification system and run it
    let check = world.resource::<JoinCheck>().0;
    let JoinDecision { accepted, reply } = world
        .run_system_with(check, attempt)
        .unwrap_or_else(|_| JoinDecision::reject());

    // reply
    // note: a ConnectionResponse packet is always sent,
    // but an additional optional packet can be sent alongside it too
    let mut server = world.resource_mut::<Server>();
    if accepted {
        server.accepted.insert(id);
        server.send(id, ConnectionResponse { accepted });
    }

    if let (Some(packet), Some(connection)) = (reply, server.connections.get(&id)) {
        connection.send(packet);
    }

    if !accepted {
        server.send(id, ConnectionResponse { accepted });
        server.connections.remove(&id);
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
fn update_server(mut server: ResMut<Server>, mut commands: Commands) {
    if let Err(e) = server.update(&mut commands) {
        error!("Error occured when updating server: {e}");
    }
}

/// Represents the server. Receives new connections, removes dead ones,
/// and handles incoming packets, sending them out again if needed.
#[derive(Debug, Resource, Default)]
pub struct Server {
    /// Listener for incoming connection requests.
    listener: Option<TcpListener>,
    /// Active connections with clients. Note: not all
    /// connections here may be authenticated.
    connections: HashMap<u64, Connection<dyn ToServer, dyn ToClient>>,
    /// Ids of all authenticated clients.
    accepted: HashSet<u64>,
    /// Id to assign to the next connection.
    next_id: u64,
}

impl Server {
    /// Create a new [`Server`]. This does nothing until the server
    /// is bound to an address.
    pub fn new() -> Self {
        Self {
            listener: None,
            connections: HashMap::new(),
            accepted: HashSet::new(),
            next_id: 0,
        }
    }
    /// Bind this server to the given address.
    pub fn bind(&mut self, address: &str) -> io::Result<()> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        self.listener = Some(listener);
        info!("Binding server to address {address}.");
        Ok(())
    }
    /// Update this server. Receive new connections, remove dead ones,
    /// and handle incoming packets.
    pub fn update(&mut self, commands: &mut Commands) -> io::Result<()> {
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
        let accepted = &mut self.accepted;
        self.connections.retain(|&id, connection| {
            let closed = connection.is_closed();
            received.extend(connection.receive().map(|packet| (id, packet)));
            if closed {
                // if this connection died, remove it from the list of authenticated clients
                accepted.remove(&id);
            }
            !closed
        });

        for (sender, packet) in received {
            // Check if this packet is either accepted and is not a connection attempt, OR
            // if it is a connection attempt (to allow it to become accepted)
            if (self.accepted.contains(&sender) && !packet.is_connection_attempt())
                || packet.is_connection_attempt()
            {
                // Each packet is responsible for sending out information to other clients as it sees fit
                // to do this, it can use the send() method in its system by requesting access to the server
                info!("Received packet {packet:?} @ server. handling..");
                packet.handle(commands, sender)
            }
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
