#![allow(dead_code)]

use manifold_protocol::crypto::KeyPair;
use manifold_protocol::noise::{Handshake, Pattern, TransportKeys};
use manifold_protocol::session::Session;
use std::collections::HashMap;
use std::path::PathBuf;

pub fn handshake_pair() -> (Handshake, Handshake) {
    let mut alice = Handshake::new(Pattern::Xx, true, &KeyPair::generate(), None, b"");
    let mut bob = Handshake::new(Pattern::Xx, false, &KeyPair::generate(), None, b"");
    bob.read_message(&alice.write_message(&[]).unwrap()).unwrap();
    alice.read_message(&bob.write_message(&[]).unwrap()).unwrap();
    bob.read_message(&alice.write_message(&[]).unwrap()).unwrap();
    (alice, bob)
}

pub fn linked_keys() -> (TransportKeys, TransportKeys) {
    let (mut alice, mut bob) = handshake_pair();
    (alice.split(), bob.split())
}

pub fn linked_sessions() -> (Session, Session) {
    let (alice, bob) = linked_keys();
    (Session::new(1, 2, alice), Session::new(2, 1, bob))
}

pub fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing fixture {}", path.display())).replace("\r\n", "\n")
}

pub fn compat() -> HashMap<String, String> {
    fixture("compat.txt")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (key, value) = line.split_once('=').expect("key=value");
            (key.to_string(), value.to_string())
        })
        .collect()
}
