use mars_link_proto::Identity;

#[test]
fn a_key_always_gives_the_same_presence_id() {
    let laptop = Identity::generate().public();
    assert_eq!(laptop.presence_id(), laptop.presence_id());
    assert_ne!(
        laptop.presence_id(),
        Identity::generate().public().presence_id()
    );
}

#[test]
fn a_presence_id_reads_as_a_random_uuid() {
    let text = Identity::generate().public().presence_id().to_string();
    let groups: Vec<usize> = text.split('-').map(str::len).collect();
    assert_eq!(groups, [8, 4, 4, 4, 12]);
    assert_eq!(&text[14..15], "4");
    assert!(matches!(&text[19..20], "8" | "9" | "a" | "b"));
}
