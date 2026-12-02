pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var catalog: catalogTopic.data
    readonly property var fonts: fontsTopic.data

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
        readonly property string shownId: fontPick.shown
        readonly property bool elsewhereBusy: page.fonts.busy === kind && !fontPick.holding && !fileChoice.running

        function pick(id: string): void {
            if (fileChoice.running)
                return
            fontPick.choose(id, (font, done) => page.run("fonts.set", { kind: group.kind, id: font }, done))
        }
        function chooseFile(): void {
            if (fontPick.holding)
                return
            fileChoice.run("", done => page.run("fonts.choose", { kind: group.kind }, done))
        }

        HeldPick { id: fontPick; inEffect: group.appliedId; oneAtATime: true }
        InFlight { id: fileChoice }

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
                near: entryNear.near
                check: group.shownId === modelData.id
                applying: fontPick.holds(modelData.id)
                onClicked: group.pick(modelData.id)
                NearView {
                    id: entryNear
                    box: page.scroller
                    item: entry
                    ahead: Tokens.fontSeenAhead
                }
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
            applying: fileChoice.running && page.fonts.busy === group.kind
            onClicked: group.chooseFile()
        }
    }

    Header { text: "Text"; first: true; busy: textGroup.elsewhereBusy }
    FontGroup {
        id: textGroup
        kind: "text"
        sample: "Lunch moved to 12:30, so meet me by the window."
        fileFace: Tokens.fontText
    }
    Header { text: "Code"; above: Tokens.groupGap; busy: codeGroup.elsewhereBusy }
    FontGroup {
        id: codeGroup
        kind: "code"
        sample: "\u{E0A0} main  if (count >= 10) return items[0];"
        fileFace: Tokens.fontMono
    }
}
