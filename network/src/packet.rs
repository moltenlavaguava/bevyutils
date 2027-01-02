use std::any::type_name;

use bevy::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::network::{ToClient, ToServer};

/// Basic connection packet. Intended to act as a basic
/// handshake between client and server, confirming if the server
/// and client are compatible with each other.
/// Sent from a client to the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionAttempt {
    kind: String,
    data: Vec<u8>,
}

impl ConnectionAttempt {
    pub(crate) fn new<T: Serialize>(data: &T) -> postcard::Result<Self> {
        Ok(Self {
            kind: type_name::<T>().into(),
            data: postcard::to_stdvec(data)?,
        })
    }

    pub(crate) fn decode<T: DeserializeOwned>(&self) -> Option<T> {
        if self.kind != type_name::<T>() {
            warn!("client sent {}; expected {}", self.kind, type_name::<T>());
            return None;
        }
        postcard::from_bytes(&self.data).ok()
    }
}

#[typetag::serde]
impl ToServer for ConnectionAttempt {
    fn handle(self: Box<Self>, commands: &mut Commands, sender: u64) {
        commands.run_system_cached_with(crate::server::process_attempt, (sender, *self));
    }
    fn is_connection_attempt(&self) -> bool {
        true
    }
}

/// The server's response to a client from a
/// [`ConnectionAttempt`].
#[derive(Debug, Serialize, Deserialize)]
pub struct ConnectionResponse {
    pub accepted: bool,
}

#[typetag::serde]
impl ToClient for ConnectionResponse {
    fn handle(self: Box<Self>, commands: &mut Commands) {
        commands.run_system_cached_with(crate::client::process_response, self.accepted);
    }
}
