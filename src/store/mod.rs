//! The database: what is in it, and who can read what.
//!
//! The tables are described in `migrations/`.

mod logins;
mod objects;
mod open;
mod permissions;
mod types;

pub use logins::{LastLogin, end_login, last_login, postpone_check, save_login};
pub use objects::{
    Entry, add, add_tagging, description, find, find_address, get, objects, remove_tagging,
    replace, select, set_trashed, taggings,
};
pub use open::{Pool, open, open_in_memory};
pub use permissions::{can_read, counts_as, groups, identities, set_groups};
