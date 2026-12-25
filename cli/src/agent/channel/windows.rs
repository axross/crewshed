//! the agent's pipe listener: today's name and today's security descriptor, which
//! grants all access to the current user and to no one else, with remote clients
//! rejected, created as the first instance of the name so a squatted name is
//! detected; the pipe crate's asynchronous listener runs it on the agent's runtime.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use interprocess::os::windows::named_pipe::pipe_mode;
use interprocess::os::windows::named_pipe::tokio::{
    DuplexPipeStream, PipeListener, RecvPipeStream, SendPipeStream,
};
use tokio::io::AsyncWrite;

use crate::instance::channel::ChannelError;
use crate::instance::roots::Roots;

use super::super::server::Abandon;
use crate::instance::windows::{control_pipe_options, creation_error};

pub type Stream = DuplexPipeStream<pipe_mode::Bytes>;

pub struct Listener {
    listener: PipeListener<pipe_mode::Bytes, pipe_mode::Bytes>,
    name: String,
}

impl Listener {
    pub fn open(roots: &Roots) -> Result<Self, ChannelError> {
        let (options, name) = control_pipe_options(roots)?;
        let listener = options
            .create_tokio_duplex::<pipe_mode::Bytes>()
            .map_err(|error| creation_error(&name, &error))?;
        Ok(Self { listener, name })
    }

    pub fn address(&self) -> String {
        self.name.clone()
    }

    pub async fn accept(&mut self) -> io::Result<Stream> {
        self.listener.accept().await
    }
}

impl Abandon for SendPipeStream<pipe_mode::Bytes> {
    fn abandon(&mut self) {
        self.assume_flushed();
    }

    // a write that is under way goes on when the half is dropped, and keeps the
    // pipe's instance. the pipe takes one write at a time, so it takes an empty one
    // only once the one before has ended: the peer has read it, or has closed
    fn poll_settled(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        AsyncWrite::poll_write(Pin::new(self), cx, &[]).map(drop)
    }
}

/// the two halves of an accepted connection; the stream closes when both are dropped.
pub fn split(
    stream: Stream,
) -> (
    RecvPipeStream<pipe_mode::Bytes>,
    SendPipeStream<pipe_mode::Bytes>,
) {
    stream.split()
}
