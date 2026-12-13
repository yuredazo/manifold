use manifold_protocol::crypto::{KeyPair, fingerprint_of, readable_fingerprint, to_hex};
use manifold_protocol::devices::{Device, DeviceBook};
use std::sync::{Arc, Mutex};

fn key() -> String {
    to_hex(&KeyPair::generate().public)
}

fn book(stored: Option<&str>) -> (DeviceBook, Arc<Mutex<Option<String>>>) {
    let saved = Arc::new(Mutex::new(None));
    let sink = saved.clone();
    let book = DeviceBook::new(stored, move |text| *sink.lock().unwrap() = Some(text.to_string()));
    (book, saved)
}

fn last(saved: &Mutex<Option<String>>) -> String {
    saved.lock().unwrap().clone().expect("the book was saved")
}

#[test]
fn a_device_is_found_by_its_public_key() {
    let key = key();
    let (mut book, _) = book(None);
    book.put(Device::new(&key, "Beta", Some("10.0.0.2:4000")));
    assert_eq!(book.find(&key).unwrap().name, "Beta");
    assert!(book.find(&self::key()).is_none());
}

#[test]
fn changes_survive_a_restart() {
    let key = key();
    let (mut first, saved) = book(None);
    first.put(Device::new(&key, "Beta", Some("10.0.0.2:4000")));
    first.update(&key, |device| Device { receive: true, send: false, ..device.clone() });
    let (second, _) = book(Some(&last(&saved)));
    let device = second.find(&key).unwrap();
    assert_eq!(device.name, "Beta");
    assert_eq!(device.address.as_deref(), Some("10.0.0.2:4000"));
    assert!(device.receive);
    assert!(!device.send);
}

#[test]
fn removing_forgets_the_device() {
    let key = key();
    let (mut book, saved) = book(None);
    book.put(Device::new(&key, "Beta", None));
    book.remove(&key);
    assert!(book.find(&key).is_none());
    assert!(!last(&saved).contains(&key));
}

#[test]
fn a_name_cannot_break_the_stored_format() {
    let key = key();
    let (mut book, saved) = book(None);
    book.put(Device::new(&key, "Evil\tName\nnext line", None));
    let (reloaded, _) = self::book(Some(&last(&saved)));
    assert_eq!(reloaded.devices().len(), 1);
    assert!(reloaded.find(&key).is_some());
}

#[test]
fn broken_lines_and_bad_keys_are_ignored() {
    let key = key();
    let stored = format!("garbage\nnot-a-key\tName\t\ttrue\tfalse\n{key}\tOk\t\ttrue\tfalse");
    let (book, _) = book(Some(&stored));
    let names: Vec<&str> = book.devices().iter().map(|device| device.name.as_str()).collect();
    assert_eq!(names, ["Ok"]);
}

#[test]
fn the_fingerprint_is_a_stable_hash_of_the_key() {
    let keys = KeyPair::generate();
    let device = Device::new(&to_hex(&keys.public), "Beta", None);
    assert_eq!(device.fingerprint().len(), 64);
    assert_eq!(device.fingerprint(), fingerprint_of(&keys.public));
    assert_eq!(readable_fingerprint(&device.fingerprint()).split(' ').count(), 4);
}

#[test]
fn other_addresses_survive_a_restart_and_the_last_used_one_stays_first() {
    let key = key();
    let (mut first, saved) = book(None);
    first.put(Device::new(&key, "Beta", Some("192.168.0.5:47200")));
    first.update(&key, |device| device.also_at(&["192.168.0.5:47200".into(), "100.64.0.9:47200".into()]));
    first.update(&key, |device| device.reached_at("100.64.0.9:47200"));
    let (second, _) = book(Some(&last(&saved)));
    let device = second.find(&key).unwrap();
    assert_eq!(device.address.as_deref(), Some("100.64.0.9:47200"));
    assert_eq!(device.addresses(), ["100.64.0.9:47200", "192.168.0.5:47200"]);
}

#[test]
fn a_line_from_before_other_addresses_still_reads() {
    let key = key();
    let (book, _) = book(Some(&format!("{key}\tBeta\t10.0.0.2:4000\ttrue\tfalse")));
    let device = book.find(&key).unwrap();
    assert_eq!(device.address.as_deref(), Some("10.0.0.2:4000"));
    assert!(device.others.is_empty());
}

#[test]
fn a_typed_address_stays_behind_the_ones_the_device_reports() {
    let device = Device::new(&key(), "Beta", Some("203.0.113.7:47200"))
        .reached_at("192.168.0.5:47200")
        .also_at(&["192.168.0.5:47200".into(), "100.64.0.9:47200".into()]);
    assert_eq!(device.addresses(), ["192.168.0.5:47200", "100.64.0.9:47200", "203.0.113.7:47200"]);
}
