//! Native command wrappers, one file per owning module. Each wrapper checks the
//! calling window, decodes the request, runs the use case on the database
//! worker and emits a change scope only after a commit.

pub mod capture;
pub mod data;
pub mod layout;
pub mod search;
pub mod tasks;
