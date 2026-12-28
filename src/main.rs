mod git;
mod payload;
mod render;

use payload::StatusPayload;
use std::io::{self, Read};

fn main() {
    let mut input = String::new();
    let _ = io::stdin().read_to_string(&mut input);

    let payload: StatusPayload = if input.trim().is_empty() {
        StatusPayload::default()
    } else {
        serde_json::from_str(&input).unwrap_or_default()
    };

    println!("{}", render::render(&payload));
}
