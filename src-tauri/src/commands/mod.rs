//! Native command wrappers, one file per owning module. Each wrapper checks the
//! calling window, decodes the request, runs the use case on the database
//! worker and emits a change scope only after a commit.

pub mod boards;
pub mod calendar;
pub mod capture;
pub mod capture_handoff;
pub mod data;
pub mod desktop;
pub mod explore;
pub mod finance;
pub mod goals;
pub mod journal;
pub mod layout;
pub mod learning;
pub mod library;
pub mod planner;
pub mod projects;
pub mod recommendations;
pub mod reminders;
pub mod resources;
pub mod reviews;
pub mod schedule;
pub mod search;
pub mod shopping;
pub mod tag_assistant;
pub mod tasks;
pub mod timeline;
pub mod utilities;
pub mod weather;
