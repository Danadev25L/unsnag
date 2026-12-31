//! Unsnag: a website that fixes itself for AI agents.
//!
//! AI visitors try real tasks on copies of the website. Where they get stuck, tiny fixes are written:
//! hidden names, roles and states that people never see. Everything is checked, the visitors try
//! again, and only what is better stays.
//!
//! The only JavaScript is in `js/`: it runs inside the website.

pub mod inside;
pub mod json;
pub mod path;
pub mod web;

pub mod app;
pub mod apply;
pub mod config;
pub mod patch;
pub mod proxy;
pub mod source;
pub mod r#static;

pub mod judge;
pub mod mcp;
pub mod probe;
pub mod scan;
pub mod snags;
pub mod states;
pub mod stats;
pub mod view;
pub mod visit;

pub mod fix;
pub mod improve;
pub mod init;
pub mod safe;

pub mod action;
pub mod args;
pub mod cli;
pub mod report;
pub mod setup;
pub mod shop;

pub use pacenote::{Error, Result};
