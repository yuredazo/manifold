use manifold_protocol::beacon::{Beacon, MAX_NAME_BYTES, decode, encode};
use std::panic::catch_unwind;

const ID: &str = "0123456789abcdef";

fn beacon(id: &str, port: u16, name: &str) -> Beacon {
    Beacon { id: id.to_string(), port, name: name.to_string() }
}

#[test]
fn a_beacon_survives_the_round_trip() {
    assert_eq!(decode(&encode(&beacon(ID, 47200, "Pixel"))), Some(beacon(ID, 47200, "Pixel")));
}

#[test]
fn a_long_name_is_cut_to_the_limit_without_splitting_a_character() {
    let name = decode(&encode(&beacon(ID, 1, &"é".repeat(50)))).unwrap().name;
    assert!(name.len() <= MAX_NAME_BYTES);
    assert!(name.chars().all(|c| c == 'é'));
}

#[test]
fn control_characters_are_dropped_from_the_name() {
    assert_eq!(decode(&encode(&beacon(ID, 1, "Pi\u{0}x\nel"))).unwrap().name, "Pixel");
}

#[test]
fn datagrams_that_are_not_beacons_are_ignored() {
    let good = encode(&beacon(ID, 47200, "Pixel"));
    let changed = |change: fn(&mut Vec<u8>)| {
        let mut bytes = good.clone();
        change(&mut bytes);
        bytes
    };
    assert_eq!(decode(&good[..10]), None);
    assert_eq!(decode(&changed(|b| b[0] = b'X')), None);
    assert_eq!(decode(&changed(|b| b[4] = 2)), None);
    assert_eq!(decode(&changed(|b| b[5..7].fill(0))), None);
    assert_eq!(decode(&good[..good.len() - 1]), None);
    assert_eq!(decode(&changed(|b| b[15] = 65)), None);
    assert_eq!(decode(&encode(&beacon(ID, 1, "\u{1} "))), None);
}

#[test]
fn trailing_bytes_from_a_later_version_do_not_matter() {
    let mut longer = encode(&beacon(ID, 47200, "Pixel"));
    longer.extend_from_slice(&[1, 2, 3]);
    assert_eq!(decode(&longer).unwrap().name, "Pixel");
}

#[test]
fn the_encoding_rejects_an_id_that_is_not_eight_bytes_of_hex() {
    for id in ["xyz", "00", "0123456789abcdef00"] {
        assert!(catch_unwind(|| encode(&beacon(id, 1, "n"))).is_err(), "{id}");
    }
}
