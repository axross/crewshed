//! a large result shared by several callers is encoded once. only the
//! envelope up to and including each caller's id needs separate storage.

use super::{
    Arc, Frame, Id, MAX_MESSAGE_BYTES, Response, RpcError, Serialize, Value, errors, io, line,
    response,
};

const BEFORE_ID: &[u8] = br#"{"jsonrpc":"2.0","id":"#;
const AFTER_ID: &[u8] = br#","result":"#;
const END: &[u8] = b"}\n";
// the shortest request id is one digit.
const ROOM: usize = MAX_MESSAGE_BYTES - BEFORE_ID.len() - 1 - AFTER_ID.len() - END.len();

pub(in crate::service) enum Delivery {
    One(Response),
    Shared(Id, SharedResult),
}

#[derive(Clone)]
pub(in crate::service) struct SharedResult(Arc<Vec<u8>>);

struct Buffer(Vec<u8>);

impl io::Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > ROOM - self.0.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl SharedResult {
    pub(in crate::service) fn encode(result: &impl Serialize) -> Result<Self, Box<RpcError>> {
        let mut buffer = Buffer(Vec::new());
        serde_json::to_writer(&mut buffer, result).map_err(|error| {
            if error.is_io() {
                errors::answer_too_large()
            } else {
                errors::fault()
            }
        })?;
        buffer.0.extend_from_slice(END);
        Ok(Self(Arc::new(buffer.0)))
    }
}

impl Delivery {
    pub(super) fn frame(self, limit: usize) -> Option<Frame> {
        let id = match self {
            Self::One(answer) => {
                if let Some(line) = line(&answer).filter(|line| line.len() <= limit) {
                    return Some(Frame::Line { line, last: false });
                }
                answer.id
            }
            Self::Shared(id, result) => {
                let mut prefix = BEFORE_ID.to_vec();
                serde_json::to_writer(&mut prefix, &id).ok()?;
                prefix.extend_from_slice(AFTER_ID);
                if prefix.len() + result.0.len() <= limit {
                    return Some(Frame::Shared {
                        prefix,
                        tail: result.0,
                    });
                }
                Some(id)
            }
        };
        let line = line(&response::<Value>(id, Err(errors::answer_too_large())))?;
        Some(Frame::Line { line, last: false })
    }
}
