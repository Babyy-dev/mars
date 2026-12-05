pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: shortcut

    required property var modelData
    property var binding: modelData
    property bool recording: false
    property string refusal
    property bool acting: false
    readonly property bool addedRow: binding.state === "added"
    readonly property bool inFamily: (binding.family ?? null) !== null
    readonly property bool editable: binding.editable || addedRow
    readonly property bool turnedOff: binding.state === "off"
    required property bool resettable
    readonly property string firstDefault: ((binding.defaults ?? [])[0] ?? []).join("+")

    signal recordAsked(bool adding)
    signal recordCancelled()
    signal keysPressed(var modifiers, int keycode)
    signal turnOffAsked()
    signal resetAsked()
    signal editAsked()
    signal removeAsked()

    function stateLine(): string {
        if (binding.state === "changed")
            return `Default: ${firstDefault}`
        if (binding.state === "taken")
            return `${firstDefault} is used by ${binding.taken_by}`
        return ""
    }

    title: binding.description
    clickable: true
    value: turnedOff && !recording ? "Off" : ""
    sub: refusal !== "" ? refusal
       : recording && inFamily ? `Hold the new keys and press any of ${binding.family}`
       : stateLine()
    subError: refusal !== ""

    trail: Component {
        Item {
            implicitWidth: shortcut.recording ? recorder.implicitWidth : combos.implicitWidth
            implicitHeight: shortcut.recording ? recorder.implicitHeight : combos.implicitHeight
            KeyCombos {
                id: combos
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                visible: !shortcut.recording
                combos: shortcut.binding.combos
            }
            KeyRecorder {
                id: recorder
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                recording: shortcut.recording
                modifiersOnly: shortcut.inFamily
                onPressed: (modifiers, keycode) => shortcut.keysPressed(modifiers, keycode)
                onCancelled: shortcut.recordCancelled()
            }
        }
    }
    detail: Component {
        Column {
            id: details
            ShortcutDemo {
                width: details.width
                binding: shortcut.binding
            }
            Row {
                x: details.width - width - Tokens.pad
                visible: shortcut.editable
                bottomPadding: Tokens.pad
                spacing: Tokens.controlGap
                Button {
                    text: "Change"
                    filled: true
                    enabled: !shortcut.acting
                    onClicked: shortcut.recordAsked(false)
                }
                Button {
                    visible: !shortcut.addedRow && !shortcut.inFamily
                    text: "Add another"
                    filled: true
                    enabled: !shortcut.acting
                    onClicked: shortcut.recordAsked(true)
                }
                Button {
                    visible: !shortcut.addedRow && !shortcut.inFamily && shortcut.binding.keys.length > 0
                    text: "Turn off"
                    filled: true
                    enabled: !shortcut.acting
                    onClicked: shortcut.turnOffAsked()
                }
                Button {
                    visible: !shortcut.addedRow && shortcut.resettable
                    text: "Reset"
                    filled: true
                    enabled: !shortcut.acting
                    onClicked: shortcut.resetAsked()
                }
                Button {
                    visible: shortcut.addedRow
                    text: "Edit…"
                    filled: true
                    enabled: !shortcut.acting
                    onClicked: shortcut.editAsked()
                }
                Button {
                    visible: shortcut.addedRow
                    text: "Remove"
                    filled: true
                    enabled: !shortcut.acting
                    onClicked: shortcut.removeAsked()
                }
            }
        }
    }
}
