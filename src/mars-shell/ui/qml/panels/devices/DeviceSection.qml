pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: section

    required property var device
    property bool open: false
    property bool dropping: false

    readonly property bool reachable: device.reachable !== false
    readonly property var extend: device.extend ?? {}
    readonly property bool extendOn: !!extend.on || extend.state === "starting"
    readonly property var blocked: device.blocked ?? {}
    readonly property var playing: device.playing ?? null
    readonly property bool sized: device.storage_free != null && device.storage_total > 0
    readonly property string facts: [Format.linkName(device.link ?? ""), device.storage_free == null ? "" : `${Format.bytes(device.storage_free)} free`]
        .filter(part => part !== "").join(" · ")
    readonly property string modelLine: [device.model ?? "", device.android ? "Android " + device.android : ""].filter(part => part !== "").join(" · ")
    readonly property var uses: [
        { control: "sound", verb: "link.sound", glyph: Tokens.glyphSound, label: "Sound" },
        { control: "webcam", verb: "link.webcam", glyph: Tokens.glyphCamera, label: "Camera" },
        { control: "microphone", verb: "link.microphone", glyph: Tokens.glyphMic, label: "Mic" },
        { control: "extend", verb: "link.extend", glyph: Tokens.glyphExtend, label: "Extend" },
        { control: "pointer", verb: "arrangement.device", glyph: Tokens.glyphPointer, label: "Pointer" }
    ]

    signal toggled()
    signal moreAsked(Item from)
    signal dropped(DragEvent drop)

    function isOn(control: string): bool {
        return control === "extend" ? extendOn : !!device[control]
    }
    function switchArgs(control: string, on: bool): var {
        return control === "pointer" ? { id: device.key, pointer: on } : { key: device.key, on: on }
    }
    function blockedWords(control: string, on: bool): string {
        const code = blocked[control] ?? null
        const stoppable = on && control !== "pointer"
        return code === null || stoppable ? "" : Format.blocked(code, control, device.name ?? "")
    }

    width: parent ? parent.width : implicitWidth
    implicitHeight: body.implicitHeight

    Column {
        id: body
        width: section.width

        DeviceHead {
            id: head
            width: section.width
            name: section.device.name ?? ""
            screen: section.device.screen ?? null
            face: section.device.face ?? null
            reachable: section.reachable
            seen: section.device.seen ?? null
            look: section.device.look ?? ""
            onLookAsked: Core.call("link.look", { key: section.device.key }, Core.logged("link.look"))
            battery: section.device.battery ?? -1
            charging: !!section.device.charging
            seconds: section.device.seconds ?? null
            low: !!section.device.low
            critical: !!section.device.critical
            hot: !!section.device.hot
            temperature: section.device.temperature ?? null
            link: section.device.link ?? ""
            summary: section.facts
            open: section.open
            playing: section.playing ? [section.playing.title, section.playing.artist].filter(part => !!part).join(" · ") : ""
            onToggled: section.toggled()
            trail: Component {
                Button {
                    id: more
                    kind: "icon"
                    glyph: Tokens.glyphMore
                    onClicked: section.moreAsked(more)
                }
            }
        }

        Grow {
            x: head.wordsX
            width: section.width - x
            open: section.open && section.reachable
            Column {
                width: parent.width
                topPadding: Tokens.controlGap + Tokens.deviceFactsAbove
                FactRow {
                    visible: section.sized
                    glyph: Tokens.glyphStorage
                    title: "Storage"
                    value: section.sized ? Format.storage(section.device.storage_free, section.device.storage_total) : ""
                    level: section.sized ? Tokens.unit(1 - section.device.storage_free / section.device.storage_total) : -1
                }
                FactRow {
                    visible: section.device.temperature != null
                    glyph: Tokens.glyphThermometer
                    title: "Temperature"
                    value: section.device.temperature != null ? Format.degrees(section.device.temperature) : ""
                }
                FactRow {
                    visible: section.modelLine !== ""
                    glyph: Tokens.glyphPhone
                    title: "Model"
                    value: section.modelLine
                }
            }
        }

        Grow {
            width: section.width
            open: section.reachable
            Row {
                id: tiles
                topPadding: Tokens.controlGap
                spacing: Tokens.controlGap
                Repeater {
                    model: section.uses
                    Tile {
                        required property var modelData
                        readonly property bool on: section.isOn(modelData.control)
                        width: (section.width - (section.uses.length - 1) * tiles.spacing) / section.uses.length
                        glyph: modelData.glyph
                        glyphSize: Tokens.deviceTileGlyph
                        text: modelData.label
                        blocked: section.blockedWords(modelData.control, on)
                        chosen: on && usable
                        sinks: true
                        onClicked: Core.call(modelData.verb, section.switchArgs(modelData.control, !on), Core.logged(modelData.verb))
                    }
                }
            }
        }
    }

    DropCover {
        anchors.fill: body
        anchors.margins: -Tokens.deviceDropRoom
        live: section.dropping && section.reachable
        name: Format.deviceCalled(section.device.name ?? "")
        onDropped: drop => section.dropped(drop)
    }
}
