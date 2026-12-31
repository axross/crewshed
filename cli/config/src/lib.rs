//! clients must be able to check a host configuration without linking the pool runtime.

pub mod checkout;
pub mod de;
pub mod fold;
pub mod inspect;
pub mod json;
pub mod profile;
pub mod validate;
pub mod view;

pub const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
