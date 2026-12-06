//! Typed provider adapters for Telic's normalized Virtual-work profile.

mod archive;

pub use archive::ResourceBackedVirtualArchive;
pub use telic_profile_protocol::virtual_work::*;
pub use telic_profile_protocol::{ProtocolError, ProtocolResult};
