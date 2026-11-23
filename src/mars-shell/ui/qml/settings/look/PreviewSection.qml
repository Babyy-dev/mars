pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: section

    required property var scheme
    required property string accentRole
    required property list<string> colours
    required property var wallpaper
    required property bool recolour
    required property real strength

    required property real previewHeight
    property string view: "desk"
    property string panel: "none"
    property bool comparing: false
    readonly property Window window: Window.window as Window
    readonly property var output: window ? window.screen : null
    readonly property real sceneWidth: output ? output.width : Tokens.settingsWidth
    readonly property real sceneHeight: output ? output.height : Tokens.settingsHeight
    readonly property real aspect: sceneWidth / sceneHeight
    readonly property real sideBoxWidth: previewHeight * aspect
    readonly property bool beside: width - sideBoxWidth - Tokens.groupGap >= 2 * Tokens.choiceListMin + Tokens.groupGap
    readonly property real boxWidth: beside ? sideBoxWidth : Math.min(width, sideBoxWidth)
    readonly property real boxHeight: Math.round(boxWidth / aspect)
    readonly property real boxY: beside ? 0 : stacked.height + Tokens.groupGap
    readonly property real panelMargin: Tokens.cardPad * 2
    readonly property real panelFrameWidth: desk.panelRect.width + 2 * panelMargin
    readonly property rect panelFrame: Qt.rect(Math.max(0, Math.min(desk.panelRect.x - panelMargin, sceneWidth - panelFrameWidth)), 0,
        panelFrameWidth, desk.panelRect.y + desk.panelRect.height + panelMargin)
    readonly property rect framed: view === "panel" ? panelFrame
        : view === "bar" ? Qt.rect(0, 0, sceneWidth / 2, Tokens.barHeight * Tokens.previewBarRows)
        : view === "code" ? desk.codeRect
        : view === "term" ? desk.termRect
        : view === "inbox" ? desk.inboxRect
        : Qt.rect(0, 0, sceneWidth, sceneHeight)

    readonly property var views: [{ key: "desk", name: "Desktop" }, { key: "bar", name: "Bar" }, { key: "code", name: "Editor" },
        { key: "term", name: "Terminal" }, { key: "inbox", name: "Inbox" }]
    readonly property var panels: [{ key: "none", name: "None" }, { key: "music", name: "Music" },
        { key: "notif", name: "Notifications" }, { key: "wifi", name: "Wi-Fi" }]

    function freeze(then: var): void { preview.freeze(then) }
    function pickPanel(key: string): void {
        panel = key
        view = key === "none" ? "desk" : "panel"
    }

    implicitHeight: beside ? boxHeight : boxY + boxHeight

    Column {
        id: sideColumn
        visible: section.beside
        x: section.boxWidth + Tokens.groupGap
        width: section.width - x
        spacing: Tokens.groupGap
        PageTitle {
            x: Tokens.pad
            glyph: Tokens.glyphPalette
            text: "Theme"
        }
        Row {
            width: parent.width
            spacing: Tokens.groupGap
            Column {
                width: (parent.width - Tokens.groupGap) / 2
                Header { text: "View"; first: true }
                ChoiceList {
                    width: parent.width
                    choices: section.views
                    chosen: section.view === "panel" ? "" : section.view
                    onPicked: key => section.view = key
                }
            }
            Column {
                width: (parent.width - Tokens.groupGap) / 2
                Header { text: "Panel"; first: true }
                ChoiceList {
                    width: parent.width
                    choices: section.panels
                    chosen: section.panel
                    onPicked: key => section.pickPanel(key)
                }
            }
        }
    }

    Column {
        id: stacked
        visible: !section.beside
        width: section.width
        spacing: Tokens.groupGap
        PageTitle {
            x: Tokens.pad
            glyph: Tokens.glyphPalette
            text: "Theme"
        }
        Flow {
            width: parent.width
            spacing: Tokens.gap
            Segmented {
                width: Math.min(implicitWidth, section.width)
                choices: section.views
                chosen: section.view === "panel" ? "" : section.view
                onPicked: key => section.view = key
            }
            Segmented {
                width: Math.min(implicitWidth, section.width)
                choices: section.panels
                chosen: section.panel
                onPicked: key => section.pickPanel(key)
            }
        }
    }

    ScreenPreview {
        id: preview
        y: section.boxY
        width: section.boxWidth
        height: section.boxHeight
        settled: desk.settled
        sceneWidth: section.sceneWidth
        sceneHeight: section.sceneHeight
        framed: section.framed
        comparing: section.comparing
        before: "Saved"
        after: "Now"
        caption: section.scheme ? section.scheme.name + (section.accentRole !== "" ? ` · ${section.accentRole.replace("_", " ")} accent` : "") : ""
        PreviewScreen {
            id: desk
            width: section.sceneWidth
            height: section.sceneHeight
            connector: section.output ? section.output.name : ""
            wallpaper: section.wallpaper
            recolour: section.recolour
            colours: section.colours
            strength: section.strength
            panel: section.panel
            scheme: section.scheme
        }
    }
}
