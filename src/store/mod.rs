//! What is saved in the database, and nothing more: who can do what is decided by
//! `engine` and `editor`.
//!
//! The tables are described in `migrations/`.

mod logins;
mod objects;
mod open;
mod types;

pub use logins::{
    LastLogin, end_login, groups, last_login, postpone_check, save_login, set_groups,
};
pub use objects::{
    Entry, add, add_tagging, description, objects, remove_tagging, replace, set_trashed, taggings,
};
pub use open::{Pool, open, open_in_memory};
