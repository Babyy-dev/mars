use mars_link_pointer::report::KEYBOARD_REPORT_ID;
use mars_link_pointer::report::MOUSE_REPORT_ID;
use mars_link_pointer::report::Report;
use mars_link_pointer::report::bluetooth_report_map;

pub const HID_SERVICE: u16 = 0x1812;
pub const BATTERY_SERVICE: u16 = 0x180f;
const HID_INFORMATION: u16 = 0x2a4a;
const REPORT_MAP: u16 = 0x2a4b;
const HID_CONTROL_POINT: u16 = 0x2a4c;
const REPORT: u16 = 0x2a4d;
const BATTERY_LEVEL: u16 = 0x2a19;
const REPORT_REFERENCE: u16 = 0x2908;
pub const LINK_SERVICE_UUID: &str = "04eb1902-c3fe-4e70-b6ca-5976138480ab";
pub const CLAIM_UUID: &str = "f5f2f305-76a9-444b-9f4c-ee8402271a83";

pub const HID_FIRST_HANDLE: u16 = 0x8000;
pub const BATTERY_FIRST_HANDLE: u16 = 0x8010;
pub const LINK_FIRST_HANDLE: u16 = 0x8020;

const HID_VERSION_1_11: [u8; 2] = [0x11, 0x01];
const NO_COUNTRY: u8 = 0;
const NORMALLY_CONNECTABLE: u8 = 0x02;
const INPUT_REPORT: u8 = 1;

const ENCRYPTED_READ: &[&str] = &["encrypt-read"];
const ENCRYPTED_NOTIFY: &[&str] = &["encrypt-read", "encrypt-notify"];
const UNANSWERED_WRITE: &[&str] = &["write-without-response"];
const AUTHENTICATED_WRITE: &[&str] = &["encrypt-authenticated-write"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReportKind {
    Mouse,
    Keyboard,
}

impl ReportKind {
    pub const BOTH: [ReportKind; 2] = [ReportKind::Mouse, ReportKind::Keyboard];

    #[must_use]
    pub fn of(report: &Report) -> ReportKind {
        match report {
            Report::Mouse(_) => ReportKind::Mouse,
            Report::Keyboard(_) => ReportKind::Keyboard,
        }
    }

    fn id(self) -> u8 {
        match self {
            ReportKind::Mouse => MOUSE_REPORT_ID,
            ReportKind::Keyboard => KEYBOARD_REPORT_ID,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Fixed(Vec<u8>),
    Report(ReportKind),
    BatteryLevel,
    ControlPoint,
    Claim,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Descriptor {
    pub uuid: String,
    pub handle: u16,
    pub flags: &'static [&'static str],
    pub value: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Characteristic {
    pub uuid: String,
    pub handle: u16,
    pub flags: &'static [&'static str],
    pub content: Content,
    pub descriptors: Vec<Descriptor>,
}

impl Characteristic {
    #[must_use]
    pub fn notifies(&self) -> bool {
        self.flags.iter().any(|flag| flag.ends_with("notify"))
    }

    fn handles(&self) -> u16 {
        let declaration_and_value = 2;
        let configuration = u16::from(self.notifies());
        let descriptors = u16::try_from(self.descriptors.len()).unwrap_or(u16::MAX);
        declaration_and_value + configuration + descriptors
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub uuid: String,
    pub handle: u16,
    pub characteristics: Vec<Characteristic>,
}

impl Service {
    #[must_use]
    pub fn handles(&self) -> u16 {
        1 + self
            .characteristics
            .iter()
            .map(Characteristic::handles)
            .sum::<u16>()
    }
}

#[must_use]
pub fn uuid16(short: u16) -> String {
    format!("0000{short:04x}-0000-1000-8000-00805f9b34fb")
}

fn plain(
    uuid: u16,
    handle: u16,
    flags: &'static [&'static str],
    content: Content,
) -> Characteristic {
    Characteristic {
        uuid: uuid16(uuid),
        handle,
        flags,
        content,
        descriptors: Vec::new(),
    }
}

fn input_report(kind: ReportKind, handle: u16) -> Characteristic {
    let reference = Descriptor {
        uuid: uuid16(REPORT_REFERENCE),
        handle: handle + 2,
        flags: ENCRYPTED_READ,
        value: vec![kind.id(), INPUT_REPORT],
    };
    Characteristic {
        descriptors: vec![reference],
        ..plain(REPORT, handle, ENCRYPTED_NOTIFY, Content::Report(kind))
    }
}

#[must_use]
pub fn database() -> Vec<Service> {
    let mut information = HID_VERSION_1_11.to_vec();
    information.extend([NO_COUNTRY, NORMALLY_CONNECTABLE]);
    let hid = Service {
        uuid: uuid16(HID_SERVICE),
        handle: HID_FIRST_HANDLE,
        characteristics: vec![
            plain(
                HID_INFORMATION,
                HID_FIRST_HANDLE + 2,
                ENCRYPTED_READ,
                Content::Fixed(information),
            ),
            plain(
                REPORT_MAP,
                HID_FIRST_HANDLE + 4,
                ENCRYPTED_READ,
                Content::Fixed(bluetooth_report_map()),
            ),
            plain(
                HID_CONTROL_POINT,
                HID_FIRST_HANDLE + 6,
                UNANSWERED_WRITE,
                Content::ControlPoint,
            ),
            input_report(ReportKind::Mouse, HID_FIRST_HANDLE + 8),
            input_report(ReportKind::Keyboard, HID_FIRST_HANDLE + 12),
        ],
    };
    let battery = Service {
        uuid: uuid16(BATTERY_SERVICE),
        handle: BATTERY_FIRST_HANDLE,
        characteristics: vec![plain(
            BATTERY_LEVEL,
            BATTERY_FIRST_HANDLE + 2,
            ENCRYPTED_READ,
            Content::BatteryLevel,
        )],
    };
    let link = Service {
        uuid: LINK_SERVICE_UUID.to_owned(),
        handle: LINK_FIRST_HANDLE,
        characteristics: vec![Characteristic {
            uuid: CLAIM_UUID.to_owned(),
            ..plain(
                0,
                LINK_FIRST_HANDLE + 2,
                AUTHENTICATED_WRITE,
                Content::Claim,
            )
        }],
    };
    vec![hid, battery, link]
}

fn content_bytes(content: &Content) -> Vec<u8> {
    match content {
        Content::Fixed(bytes) => bytes.clone(),
        Content::Report(kind) => vec![b'r', kind.id()],
        Content::BatteryLevel => b"battery".to_vec(),
        Content::ControlPoint => b"control".to_vec(),
        Content::Claim => b"claim".to_vec(),
    }
}

fn canonical(services: &[Service]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut field = |part: &[u8]| {
        bytes.extend(u32::try_from(part.len()).unwrap_or(u32::MAX).to_le_bytes());
        bytes.extend(part);
    };
    for service in services {
        field(service.uuid.as_bytes());
        field(&service.handle.to_le_bytes());
        for characteristic in &service.characteristics {
            field(characteristic.uuid.as_bytes());
            field(&characteristic.handle.to_le_bytes());
            field(characteristic.flags.join(",").as_bytes());
            field(&content_bytes(&characteristic.content));
            for descriptor in &characteristic.descriptors {
                field(descriptor.uuid.as_bytes());
                field(&descriptor.handle.to_le_bytes());
                field(descriptor.flags.join(",").as_bytes());
                field(&descriptor.value);
            }
        }
    }
    bytes
}

#[must_use]
pub fn fingerprint(services: &[Service]) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    canonical(services)
        .into_iter()
        .fold(FNV_OFFSET, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN_FINGERPRINT: u64 = 12_204_878_029_247_302_377;

    #[test]
    fn the_database_never_changes_without_meaning_to() {
        assert_eq!(fingerprint(&database()), fingerprint(&database()));
        assert_eq!(
            fingerprint(&database()),
            KNOWN_FINGERPRINT,
            "the GATT database changed: bonded devices hang on a changed database"
        );
    }

    #[test]
    fn handles_are_contiguous_with_room_for_each_configuration_descriptor() {
        let services = database();
        let mut previous_end = 0;
        for service in &services {
            assert!(service.handle > previous_end);
            let mut next = service.handle + 1;
            for characteristic in &service.characteristics {
                assert_eq!(characteristic.handle, next + 1, "{}", characteristic.uuid);
                next = characteristic.handle + 1 + u16::from(characteristic.notifies());
                for descriptor in &characteristic.descriptors {
                    assert_eq!(descriptor.handle, next);
                    next += 1;
                }
            }
            assert_eq!(next, service.handle + service.handles());
            previous_end = next - 1;
        }
    }

    #[test]
    fn each_input_report_names_its_id() {
        let hid = &database()[0];
        let references: Vec<&[u8]> = hid
            .characteristics
            .iter()
            .filter(|characteristic| matches!(characteristic.content, Content::Report(_)))
            .map(|characteristic| characteristic.descriptors[0].value.as_slice())
            .collect();
        assert_eq!(
            references,
            [
                &[MOUSE_REPORT_ID, INPUT_REPORT],
                &[KEYBOARD_REPORT_ID, INPUT_REPORT]
            ]
        );
    }

    #[test]
    fn only_the_reports_notify() {
        let notifying: Vec<Content> = database()
            .into_iter()
            .flat_map(|service| service.characteristics)
            .filter(Characteristic::notifies)
            .map(|characteristic| characteristic.content)
            .collect();
        assert_eq!(
            notifying,
            [
                Content::Report(ReportKind::Mouse),
                Content::Report(ReportKind::Keyboard)
            ]
        );
    }
}
