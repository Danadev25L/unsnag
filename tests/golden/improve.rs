//! Does version 2 compare rounds and count what fixes do like version 1? How to run it stands in `lines.rs`.

use super::*;
use crate::fix::lines::{Count, Files, browser, lines, to};
use crate::json;
use serde_json::{Value, json};

#[tokio::test]
#[ignore = "needs the lines of version 1"]
async fn rounds_and_what_fixes_do() {
    let (mut files, mut n, b) = (Files::default(), Count::default(), browser().await);
    for l in lines("pure.jsonl", &["better"]) {
        let visits = &files.get(&l["file"]).visits;
        let take = |at: &Value| to::<Vec<usize>>(at).into_iter().map(|i| visits[i].clone()).collect::<Vec<_>>();
        n.check("better", &l["out"], &better(&take(&l["take"]), &take(&l["other"])));
    }
    for l in lines("pages.jsonl", &["named"]) {
        let pages = files.pages(&l["file"], &l["pages"]);
        let (left, named) = named(&b, &pages, &to::<Vec<Fix>>(&l["fixes"]), &to::<Vec<Visit>>(&l["visits"])).await.expect("a review");
        n.check("left", &l["out"]["left"], &left);
        n.check("named", &l["out"]["named"], &named);
    }
    b.close().await;
    n.done();
}

/// What a file keeps of visits is less than what they are, and where they got stuck is worked out when it is written.
fn short(old: &Value, new: &mut Value) -> Value {
    let mut old = old.clone();
    for (a, b) in old.as_array_mut().into_iter().flatten().zip(new.as_array_mut().into_iter().flatten()) {
        if let (Some(a), Some(b)) = (a.as_object_mut(), b.as_object_mut()) {
            a.shift_remove("stuck");
            b.retain(|key, _| a.contains_key(key));
        }
    }
    old
}

/// `UNSNAG_RESULTS`: files `result.json` that version 1 has written, with a space between them
#[test]
#[ignore = "needs results of version 1"]
fn a_result_is_written_like_it_was_read() {
    let mut n = Count::default();
    for file in std::env::var("UNSNAG_RESULTS").expect("the names of the files").split_whitespace() {
        let mut old = json::parse(&std::fs::read_to_string(file).expect("a result")).expect("JSON");
        let result: Outcome = to(&old);
        let mut new = json!(result);
        // Whoever writes the file says it even if nothing is lost.
        new["lost"] = json!(result.lost);
        for key in ["before", "after"] {
            old[key] = short(&old[key], &mut new[key]);
        }
        for (key, value) in new.as_object().into_iter().flatten() {
            n.check(key, &old[key], value);
        }
        n.check("all of it, and its order", &old, &new);
    }
    n.done();
}
