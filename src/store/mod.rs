//! What is saved in the database, and nothing more: who can do what is decided by
//! `engine` and `editor`.
//!
//! The tables are described in `migrations/`.

mod logins;
mod objects;
mod open;
mod settings;
mod transaction;
mod types;

pub use logins::{LastLogin, end_login, last_login, postpone_check, save_login, set_groups};
pub use objects::{
    Entry, Saved, add, add_tagging, delete, description, remove_tagging, replace, set_trashed,
};
pub use open::{Pool, open, open_in_memory};
pub use settings::{set_sidebar, sidebar};
pub use transaction::{Rows, Transaction, everything};
