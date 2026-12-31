//! `unsnag setup`: tells the AI programs on this computer about Unsnag. Pacenote knows how each of them wants it.

use crate::args::Given;
use pacenote::Result;
use pacenote::setup::{Ask, Connect, connect};
use std::sync::Arc;

/// Connects Unsnag with these programs, or takes it out again. Returns the exit code.
/// `print` is for what was asked for, `say` for what only accompanies it. Without `ask` nobody is there to agree.
pub async fn setup(v: &Given, print: fn(&str), say: fn(&str), ask: Option<Ask>) -> Result<u8> {
    let done = connect(Connect {
        name: "unsnag".into(),
        title: "Unsnag".into(),
        only: v.rest.clone(),
        print: v.has("print"),
        remove: v.has("remove"),
        yes: v.has("yes"),
        npx: v.has("npx"),
        browser: true,
        say: Some(Arc::new(if v.has("print") { print } else { say })),
        ask,
        example: "use unsnag to check my website on http://localhost:3000".into(),
        ..Connect::default()
    });
    Ok(if done.await?.ok { 0 } else { 2 })
}
