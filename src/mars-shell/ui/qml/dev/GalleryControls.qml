pragma ComponentBehavior: Bound
import QtQuick

Glass {
    id: controls
    readonly property alias hero: hero
    readonly property alias search: search
    readonly property alias plainField: plainField
    readonly property alias password: password
    readonly property alias multi: multi
    readonly property alias under: under
    readonly property alias volume: volume
    readonly property alias marksSlider: marksSlider
    readonly property alias sw1: sw1
    readonly property alias sw2: sw2
    readonly property alias forget: forget
    readonly property alias connectButton: connectButton
    readonly property alias passRow: passRow
    readonly property alias reactions: reactions
    property Item saverTile: null
    signal passwordEditAsked(string value)

    padded: true
    width: 360
    height: ccol.implicitHeight + 2 * Tokens.pad + 2

    Column {
        id: ccol
        width: parent.width
        spacing: 10
        Field { id: hero; kind: "hero"; width: parent.width; placeholder: "Search apps, windows, or the web" }
        Field { id: search; kind: "search"; width: parent.width; placeholder: "Search" }
        Field { id: search2; kind: "search"; width: parent.width; placeholder: "Search"; text: "hello wor" }
        Field { id: plainField; width: parent.width; placeholder: "Name" }
        Field { id: password; width: parent.width; placeholder: "Password"; password: true; text: "secret" }
        MultilineField { id: multi; width: parent.width; placeholder: "Message" }
        MultilineField {
            width: parent.width
            text: "A message of a few words that wraps onto a second line inside the field as it grows"
        }
        Row {
            spacing: 8
            Button { id: connectButton; kind: "primary"; text: "Connect"; onClicked: Shell.log("button: connect") }
            Button { kind: "primary"; text: "Join"; enabled: false }
            Button { kind: "icon"; glyph: Tokens.glyphSettings }
            Button { id: forget; text: "Forget"; onClicked: Shell.log("button: forget") }
            Button { text: "Cancel"; filled: true }
        }
        Flow {
            id: installs
            property int stage: 0
            readonly property bool busy: stage > 0 && stage < 5
            readonly property real progress: stage === 2 ? 0.35 : stage === 3 ? 0.9 : -1
            readonly property bool cancellable: stage < 4
            readonly property string label: stage === 5 ? "Open" : "Install"
            function step(): void { stage = (stage + 1) % 6 }
            width: parent.width
            spacing: 8
            ProgressButton {
                label: installs.label
                busy: installs.busy
                progress: installs.progress
                cancellable: installs.cancellable
                onClicked: installs.step()
                onCancelled: installs.stage = 0
            }
            ProgressButton {
                primary: true
                label: installs.label
                busy: installs.busy
                progress: installs.progress
                cancellable: installs.cancellable
                onClicked: installs.step()
                onCancelled: installs.stage = 0
            }
            ProgressButton { label: "Install"; blocked: "Can't install while offline" }
            Button { text: "Step"; onClicked: installs.step() }
        }
        Row {
            id: tiles
            spacing: 8
            width: parent.width
            property string mode: "balanced"
            Repeater {
                model: [[Tokens.glyphProfileSaver, "Saver", "saver"], [Tokens.glyphPower, "Balanced", "balanced"], [Tokens.glyphProfileFast, "Fast", "fast"]]
                delegate: Tile {
                    required property var modelData
                    Component.onCompleted: if (modelData[2] === "saver") controls.saverTile = this
                    width: (tiles.width - 16) / 3
                    height: 56
                    glyph: modelData[0]
                    text: modelData[1]
                    chosen: tiles.mode === modelData[2]
                    onClicked: tiles.mode = modelData[2]
                }
            }
        }
        Column {
            width: parent.width
            Slider { id: volume; width: parent.width; value: 0.4; onMoved: v => { value = v; Shell.log(`slider: ${v.toFixed(3)}`) } }
            Slider {
                id: marksSlider
                width: parent.width
                from: 50; to: 100; step: 5; value: 80
                onMoved: v => value = v
                marks: [[50, "50"], [60, "60"], [70, "70"], [80, "80"], [90, "90"], [100, "100"]]
            }
        }
        Row {
            spacing: 12
            Switch { id: sw1; checked: true; onToggled: on => { checked = on; Shell.log(`switch: ${on}`) } }
            Switch { id: sw2; checked: false; onToggled: on => { checked = on; Shell.log(`switch 2: ${on}`) } }
            Switch { checked: true; enabled: false }
        }
        Group {
            width: parent.width
            SettingsRow { title: "Name"; value: "Hetairoi" }
            SettingsRow { id: passRow; title: "Password"; value: "hunter22"; clickable: true; onClicked: controls.passwordEditAsked(value) }
            SettingsRow { title: "Plain value"; value: "12%" }
        }
        Row {
            id: reactions
            spacing: 2
            Repeater {
                model: ["\u{1F44D}", "\u{2764}\u{FE0F}", "\u{1F602}", "\u{1F62E}", "\u{1F622}", "\u{1F64F}"]
                delegate: Button {
                    required property string modelData
                    text: modelData
                    sinks: true
                    lift: 1.2
                }
            }
        }
        Field { id: under; width: parent.width; placeholder: "Under the menu" }
    }
}
