pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: device

    required property var thing
    required property var act

    spacing: 0

    readonly property var display: thing.display ?? ({})
    readonly property bool displaying: (display.state ?? "off") !== "off"
    readonly property string displaySub: display.state === "starting" ? "Connecting…"
        : display.state === "paused" ? "Waiting for the device…"
        : !displaying ? (display.detail ?? "")
        : ""

    Column {
        x: Tokens.pad
        width: parent.width - 2 * Tokens.pad
        Txt {
            width: parent.width
            role: "headline"
            elide: Text.ElideRight
            text: device.thing.name ?? ""
        }
        Txt {
            width: parent.width
            visible: text !== ""
            role: "sub"
            elide: Text.ElideRight
            text: device.thing.detail ?? ""
        }
    }
    Gap {}

    SettingsGroup {
        width: parent.width
        SettingsRow {
            visible: !!device.display.able
            title: "Use as display"
            sub: device.displaySub
            trail: Component {
                Switch {
                    id: displaySwitch
                    checked: device.displaying
                    onToggled: on => device.act("arrangement.display", { id: device.thing.id, on: on },
                                                () => displaySwitch.checked = Qt.binding(() => device.displaying))
                }
            }
        }
        SettingsRow {
            title: "Share pointer and keyboard"
            sub: device.displaying ? "Off while it's a display" : (device.thing.pointer_note ?? "")
            enabled: !device.displaying && !!device.thing.pointer_able
            trail: Component {
                Switch {
                    id: pointerSwitch
                    checked: !!device.thing.pointer
                    onToggled: on => device.act("arrangement.device", { id: device.thing.id, pointer: on },
                                                () => pointerSwitch.checked = Qt.binding(() => !!device.thing.pointer))
                }
            }
        }
        SettingsRow {
            visible: !!device.thing.can_pair
            title: "Bluetooth"
            trail: Component {
                Button {
                    text: device.thing.pair_asked ? "Ask again" : "Pair over Bluetooth"
                    filled: true
                    onClicked: device.act("arrangement.pair_bluetooth", { id: device.thing.id }, null)
                }
            }
        }
    }
}
