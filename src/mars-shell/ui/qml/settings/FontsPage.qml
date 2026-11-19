pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property var catalog: catalogTopic.data
    readonly property var fonts: fontsTopic.data
    property string error

    function act(verb: string, args: var, group: FontGroup): void {
        error = ""
        Core.call(verb, args, (ok, reply) => {
            group.settled()
            if (!ok)
                page.error = reply.msg ?? reply.code ?? ""
        })
    }

    Topic { id: catalogTopic; name: "fonts.catalog" }
    Topic { id: fontsTopic; name: "fonts" }

    component FontGroup: SettingsGroup {
        id: group

        required property string kind
        required property string sample
        required property string fileFace
        readonly property var entries: page.catalog[kind] ?? []
        readonly property var applied: page.fonts[kind] ?? ({})
        readonly property string appliedId: applied.id ?? ""
        readonly property string shownId: picking !== "" ? picking : appliedId
        readonly property bool elsewhereBusy: page.fonts.busy === kind && picking === "" && !choosing
        readonly property real viewTop: list.flick.contentY - y
        readonly property real viewBottom: list.flick.contentY + list.flick.height - y
        property string picking
        property bool choosing: false

        function nearView(top: real, bottom: real): bool {
            return top < viewBottom + Tokens.fontSeenAhead && bottom > viewTop - Tokens.fontSeenAhead
        }
        function pick(id: string): void {
            if (id === shownId || picking !== "" || choosing)
                return
            picking = id
            page.act("fonts.set", { kind: kind, id: id }, group)
        }
        function chooseFile(): void {
            if (picking !== "" || choosing)
                return
            choosing = true
            page.act("fonts.choose", { kind: kind }, group)
        }
        function settled(): void {
            picking = ""
            choosing = false
        }

        x: page.inset
        width: page.contentWidth

        Repeater {
            model: group.entries
            FontRow {
                id: entry
                required property var modelData
                required property int index
                family: modelData.family
                preview: modelData.preview ?? ""
                sub: group.sample
                value: index === 0 ? "Default" : ""
                near: group.nearView(entry.y, entry.y + entry.height)
                check: group.shownId === modelData.id
                applying: group.picking === modelData.id
                onClicked: group.pick(modelData.id)
            }
        }
        FontRow {
            readonly property bool inUse: group.shownId === "file"
            family: inUse ? group.applied.family ?? "" : "Use a font file…"
            face: inUse ? group.fileFace : ""
            preview: ""
            sub: inUse ? group.sample : ".ttf or .otf"
            value: inUse ? "Change" : ""
            near: false
            check: inUse
            applying: group.choosing && page.fonts.busy === group.kind
            onClicked: group.chooseFile()
        }
    }

    Txt {
        id: failure
        x: page.inset + Tokens.pad
        y: Tokens.settingsPaneX
        width: page.contentWidth - 2 * Tokens.pad
        visible: text !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        y: page.error !== "" ? failure.y + failure.implicitHeight : 0
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            id: list
            anchors.fill: parent
            maxHeight: height

            Gap { height: Tokens.settingsPaneX }
            Header { x: page.inset; width: page.contentWidth; text: "Text"; first: true; busy: textGroup.elsewhereBusy }
            FontGroup {
                id: textGroup
                kind: "text"
                sample: "Lunch moved to 12:30, so meet me by the window."
                fileFace: Tokens.fontText
            }
            Header { x: page.inset; width: page.contentWidth; text: "Code"; above: Tokens.groupGap; busy: codeGroup.elsewhereBusy }
            FontGroup {
                id: codeGroup
                kind: "code"
                sample: "\u{E0A0} main  if (count >= 10) return items[0];"
                fileFace: Tokens.fontMono
            }
            Gap { height: Tokens.settingsPaneBottom }
        }
    }
}
