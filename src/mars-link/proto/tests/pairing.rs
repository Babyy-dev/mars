#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::net::SocketAddr;

use mars_link_proto::Identity;
use mars_link_proto::JoinRequest;
use mars_link_proto::Joining;
use mars_link_proto::OneTimeSecret;
use mars_link_proto::PairingCode;
use mars_link_proto::PairingError;

fn code(laptop: &Identity, secret: &OneTimeSecret) -> PairingCode {
    PairingCode {
        laptop: laptop.public(),
        secret: secret.clone(),
        addresses: vec![
            "10.42.0.1:51234".parse().unwrap(),
            "[fd00::1]:51234".parse().unwrap(),
        ],
    }
}

#[test]
fn both_sides_end_with_each_others_key_and_name_and_one_secret() {
    let laptop = Identity::generate();
    let device = Identity::generate();
    let secret = OneTimeSecret::generate();

    let (joining, hello) = Joining::start(&device, &code(&laptop, &secret), "Galaxy Tab");
    let request = JoinRequest::read(&laptop, &secret, &hello).unwrap();
    assert_eq!(request.device(), device.public());
    assert_eq!(request.device_name(), "Galaxy Tab");

    let (reply, on_laptop) = request.accept("laptop");
    let on_device = joining.finish(&reply).unwrap();

    assert_eq!(on_device.peer, laptop.public());
    assert_eq!(on_device.peer_name, "laptop");
    assert_eq!(on_laptop.peer, device.public());
    assert!(on_device.secret == on_laptop.secret);
}

#[test]
fn a_different_one_time_secret_is_rejected_on_the_first_message() {
    let laptop = Identity::generate();
    let device = Identity::generate();
    let shown = OneTimeSecret::generate();
    let photographed = OneTimeSecret::generate();

    let (_, hello) = Joining::start(&device, &code(&laptop, &photographed), "phone");
    assert!(matches!(
        JoinRequest::read(&laptop, &shown, &hello),
        Err(PairingError::Rejected)
    ));
}

#[test]
fn two_pairings_never_share_a_secret() {
    let laptop = Identity::generate();
    let device = Identity::generate();
    let secret = OneTimeSecret::generate();
    let pair_once = || {
        let (joining, hello) = Joining::start(&device, &code(&laptop, &secret), "phone");
        let (reply, _) = JoinRequest::read(&laptop, &secret, &hello)
            .unwrap()
            .accept("laptop");
        joining.finish(&reply).unwrap().secret
    };
    assert!(pair_once() != pair_once());
}

#[test]
fn long_names_are_cut_on_a_character_boundary() {
    let laptop = Identity::generate();
    let device = Identity::generate();
    let secret = OneTimeSecret::generate();
    let long_name = "é".repeat(40);

    let (_, hello) = Joining::start(&device, &code(&laptop, &secret), &long_name);
    let request = JoinRequest::read(&laptop, &secret, &hello).unwrap();
    assert_eq!(request.device_name(), "é".repeat(32));
}

#[test]
fn a_pairing_code_survives_text() {
    let laptop = Identity::generate();
    let secret = OneTimeSecret::generate();
    let text = code(&laptop, &secret).to_string();
    let parsed: PairingCode = text.parse().unwrap();

    assert!(text.starts_with("mars-link:1:"));
    assert_eq!(parsed.laptop, laptop.public());
    assert!(parsed.secret == secret);
    let expected: Vec<SocketAddr> = code(&laptop, &secret).addresses;
    assert_eq!(parsed.addresses, expected);
}

#[test]
fn a_cut_pairing_code_is_refused() {
    let laptop = Identity::generate();
    let text = code(&laptop, &OneTimeSecret::generate()).to_string();
    assert!(text[..40].parse::<PairingCode>().is_err());
    assert!("hello".parse::<PairingCode>().is_err());
}
