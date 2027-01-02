use bevy::prelude::*;
use std::{
    fmt::Debug,
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    thread,
};

const MAX_MESSAGE_SIZE: usize = 1_000_000;

use crossbeam_channel::{Receiver, Sender, unbounded};
use serde::{Serialize, de::DeserializeOwned};

/// Packet that goes from a client to the server.
/// To create a new packet type, add the `#[typetag::serde]`
/// attribute to the trait implementation, and derive
/// serde's [`Serialize`] and [`Deserialize`] traits.
#[typetag::serde]
pub trait ToServer: Send + Debug {
    /// Handle this incoming packet. Use commands to spawn a system to
    /// access resources or send a reply packet.
    fn handle(self: Box<Self>, commands: &mut Commands, sender: u64);
    /// Used to determine if this is the first packet being sent to the server
    /// to establish a connection.
    fn is_connection_attempt(&self) -> bool {
        false
    }
}
/// Packet that goes from the server to a client.
/// To create a new packet type, add the `#[typetag::serde]`
/// attribute to the trait implementation, and derive
/// serde's [`Serialize`] and [`Deserialize`] traits.
#[typetag::serde]
pub trait ToClient: Send + Debug {
    /// Handle this incoming packet. Use commands to spawn a system to
    /// access resources or send a reply packet.
    fn handle(self: Box<Self>, commands: &mut Commands);
}

/// Represents an active connection between a client and server.
/// Both the `Client` and `Server` have a `Connection`.
#[derive(Debug)]
pub struct Connection<In: ?Sized, Out: ?Sized> {
    tx: Sender<Box<Out>>,
    rx: Receiver<Box<In>>,
    recv_thread: thread::JoinHandle<()>,
    // used so connection can shut down socket when it's done
    stream: TcpStream,
}
impl<In, Out> Connection<In, Out>
where
    In: 'static + ?Sized,
    Out: 'static + ?Sized,
    Box<In>: DeserializeOwned + Send,
    Box<Out>: Serialize + Send,
{
    /// Create a new `Connection`. Requires a tcp connection.
    /// TODO: doc this better
    pub fn new(stream: TcpStream) -> io::Result<Self> {
        let mut reader = stream.try_clone()?;
        let mut writer = stream.try_clone()?;
        let (tx, out_rx) = unbounded::<Box<Out>>();
        let (in_tx, rx) = unbounded::<Box<In>>();
        thread::spawn(move || {
            for packet in out_rx {
                if let Err(e) = write_packet(&mut writer, &packet) {
                    error!("send failed: {e}");
                    break;
                }
            }
        });
        let recv_thread = thread::spawn(move || {
            loop {
                match read_packet(&mut reader) {
                    Ok(p) => {
                        if in_tx.send(p).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        error!("receive stopped: {e}");
                        break;
                    }
                }
            }
        });

        Ok(Self {
            tx,
            rx,
            recv_thread,
            stream,
        })
    }
    /// TODO: doc this function
    pub fn send(&self, packet: Box<Out>) {
        let _ = self.tx.send(packet);
    }
    /// TODO: doc this function
    pub fn receive(&self) -> impl Iterator<Item = Box<In>> {
        self.rx.try_iter()
    }
    /// TODO: doc this function
    pub fn is_closed(&self) -> bool {
        self.recv_thread.is_finished()
    }
}

/// Close socket when connection gets dropped
impl<In: ?Sized, Out: ?Sized> Drop for Connection<In, Out> {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Read);
    }
}

/// TODO: doc this function
fn write_packet<T: Serialize>(writer: &mut impl Write, packet: &T) -> io::Result<()> {
    let bytes = postcard::to_stdvec(packet).map_err(io::Error::other)?;
    if bytes.len() > MAX_MESSAGE_SIZE {
        return Err(io::Error::other("packet too large"));
    }
    writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
    writer.write_all(&bytes)
}

/// TODO: doc this function
fn read_packet<T: DeserializeOwned>(reader: &mut impl Read) -> io::Result<T> {
    let mut len = [0; 4];
    reader.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_MESSAGE_SIZE {
        return Err(io::Error::other("packet too large"));
    }
    let mut bytes = vec![0; len];
    reader.read_exact(&mut bytes)?;
    postcard::from_bytes(&bytes).map_err(io::Error::other)
}
