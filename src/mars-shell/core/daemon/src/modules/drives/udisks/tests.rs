use serde_json::json;

use super::*;

fn bytes(text: &str) -> Value {
    let mut bytes: Vec<u8> = text.bytes().collect();
    bytes.push(0);
    json!(bytes)
}

fn objects() -> Objects {
    let mut recorded = removable_objects();
    let internal = internal_objects();
    recorded
        .as_object_mut()
        .unwrap()
        .extend(internal.as_object().unwrap().clone());
    serde_json::from_value(recorded).unwrap()
}

fn removable_objects() -> Value {
    json!({
        "/org/freedesktop/UDisks2/drives/Stick": {
            "org.freedesktop.UDisks2.Drive": {"Vendor": "SanDisk", "Model": "Cruzer", "Removable": true,
                "ConnectionBus": "usb", "Ejectable": true, "CanPowerOff": true, "Media": "thumb"}
        },
        "/org/freedesktop/UDisks2/block_devices/sdb1": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Stick",
                "Size": 16_000_000_000_u64, "IdLabel": "PHOTOS", "IdType": "vfat", "HintIgnore": false,
                "HintSystem": false, "CryptoBackingDevice": "/"},
            "org.freedesktop.UDisks2.Filesystem": {"MountPoints": [bytes("/run/media/me/PHOTOS")]},
            "org.freedesktop.UDisks2.Partition": {"Type": "0x0c"}
        },
        "/org/freedesktop/UDisks2/block_devices/sdb2": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Stick",
                "Size": 2_000_000_000_u64, "IdLabel": "", "IdType": "crypto_LUKS", "CryptoBackingDevice": "/"},
            "org.freedesktop.UDisks2.Encrypted": {"CleartextDevice": "/org/freedesktop/UDisks2/block_devices/dm_2d1"},
            "org.freedesktop.UDisks2.Partition": {"Type": "0x83"}
        },
        "/org/freedesktop/UDisks2/block_devices/dm_2d1": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/", "Size": 1_900_000_000_u64, "IdLabel": "vault",
                "IdType": "ext4", "CryptoBackingDevice": "/org/freedesktop/UDisks2/block_devices/sdb2"},
            "org.freedesktop.UDisks2.Filesystem": {"MountPoints": [bytes("/run/media/me/vault")]}
        },
        "/org/freedesktop/UDisks2/drives/Card": {
            "org.freedesktop.UDisks2.Drive": {"Vendor": "", "Model": "", "MediaRemovable": true,
                "ConnectionBus": "sdio", "Ejectable": false, "CanPowerOff": false, "Media": "flash_sd"}
        },
        "/org/freedesktop/UDisks2/block_devices/mmcblk0p1": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Card",
                "Size": 64_000_000_000_u64, "IdLabel": "", "IdType": "exfat"},
            "org.freedesktop.UDisks2.Filesystem": {"MountPoints": []}
        }
    })
}

fn internal_objects() -> Value {
    json!({
        "/org/freedesktop/UDisks2/drives/Nvme": {
            "org.freedesktop.UDisks2.Drive": {"Vendor": "", "Model": "Samsung SSD", "Removable": false,
                "ConnectionBus": "", "Ejectable": false, "CanPowerOff": false}
        },
        "/org/freedesktop/UDisks2/block_devices/nvme0n1p1": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Nvme", "IdType": "vfat",
                "HintSystem": true},
            "org.freedesktop.UDisks2.Filesystem": {"MountPoints": [bytes("/boot")]},
            "org.freedesktop.UDisks2.Partition": {"Type": "C12A7328-F81F-11D2-BA4B-00A0C93EC93B"}
        },
        "/org/freedesktop/UDisks2/block_devices/nvme0n1p2": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Nvme", "IdType": "ext4",
                "HintSystem": true},
            "org.freedesktop.UDisks2.Filesystem": {"MountPoints": [bytes("/")]}
        },
        "/org/freedesktop/UDisks2/block_devices/nvme0n1p3": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Nvme", "IdType": "swap",
                "IdUsage": "other", "HintSystem": true}
        },
        "/org/freedesktop/UDisks2/block_devices/nvme0n1p4": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Nvme", "IdType": "ntfs",
                "IdLabel": "Data", "Size": 500_000_000_000_u64, "HintSystem": true},
            "org.freedesktop.UDisks2.Filesystem": {"MountPoints": []}
        },
        "/org/freedesktop/UDisks2/block_devices/nvme0n1p5": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Nvme", "IdType": "ext4",
                "HintIgnore": true},
            "org.freedesktop.UDisks2.Filesystem": {"MountPoints": []}
        },
        "/org/freedesktop/UDisks2/block_devices/nvme0n1p6": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/org/freedesktop/UDisks2/drives/Nvme",
                "IdType": "crypto_LUKS", "HintSystem": true},
            "org.freedesktop.UDisks2.Encrypted": {"CleartextDevice": "/"}
        },
        "/org/freedesktop/UDisks2/block_devices/loop0": {
            "org.freedesktop.UDisks2.Block": {"Drive": "/", "IdType": "squashfs"},
            "org.freedesktop.UDisks2.Filesystem": {"MountPoints": [bytes("/run/media/me/snap")]}
        },
        "/org/freedesktop/UDisks2/Manager": {"org.freedesktop.UDisks2.Manager": {"Version": "2.11"}}
    })
}

#[test]
fn shows_removable_media_and_internal_data_but_never_system_partitions() {
    let rows = rows(&objects());
    let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(
        ids,
        ["mmcblk0p1", "sdb1", "dm_2d1", "nvme0n1p4", "nvme0n1p6"]
    );
}

#[test]
fn rows_carry_mounts_names_and_what_can_be_done() {
    let rows = rows(&objects());
    let find = |id: &str| rows.iter().find(|row| row.id == id).unwrap();
    let stick = find("sdb1");
    assert_eq!(stick.name, "PHOTOS");
    assert_eq!(stick.kind, Kind::Usb);
    assert_eq!(stick.path.as_deref(), Some("/run/media/me/PHOTOS"));
    assert_eq!(
        stick.can,
        Can {
            mount: false,
            unmount: true,
            eject: true,
            power_off: true
        }
    );
    let card = find("mmcblk0p1");
    assert_eq!(
        (card.name.as_str(), card.kind, card.mounted),
        ("64 GB drive", Kind::Card, false)
    );
    assert_eq!(
        card.can,
        Can {
            mount: true,
            unmount: false,
            eject: true,
            power_off: false
        }
    );
    let vault = find("dm_2d1");
    assert_eq!((vault.name.as_str(), vault.kind), ("vault", Kind::Usb));
    let data = find("nvme0n1p4");
    assert_eq!(
        (data.kind, data.removable, data.fs.as_str()),
        (Kind::Internal, false, "ntfs")
    );
    assert_eq!(
        data.can,
        Can {
            mount: true,
            ..Can::default()
        }
    );
    let locked = find("nvme0n1p6");
    assert!(locked.locked);
    assert_eq!(locked.name, "Samsung SSD");
    assert_eq!(locked.can, Can::default());
}

#[test]
fn removal_unmounts_cleartext_first_then_locks_then_ejects() {
    let objects = objects();
    let plan = removal(&objects, "/org/freedesktop/UDisks2/block_devices/sdb1").unwrap();
    assert_eq!(
        plan,
        Removal {
            unmount: vec![
                "/org/freedesktop/UDisks2/block_devices/dm_2d1".into(),
                "/org/freedesktop/UDisks2/block_devices/sdb1".into(),
            ],
            lock: vec!["/org/freedesktop/UDisks2/block_devices/sdb2".into()],
            drive: "/org/freedesktop/UDisks2/drives/Stick".into(),
            eject: true,
            power_off: true,
        }
    );
}

#[test]
fn ids_name_one_block_object() {
    assert_eq!(
        block_path("sdb1").as_deref(),
        Some("/org/freedesktop/UDisks2/block_devices/sdb1")
    );
    for bad in ["", "..", "a/b"] {
        assert_eq!(block_path(bad), None, "{bad}");
    }
}
