pragma ComponentBehavior: Bound
import QtQuick

ExpandPage {
    id: appPage

    required property string appId
    property url startIcon
    property string startGlyph
    property string startName
    property string backText
    property bool backShown: true
    property bool rested: false
    signal backAsked()
    signal installAsked(string id)
    signal removeAsked(string id)
    signal shotPicked(string name, var shots, int index)

    readonly property var shown: appTopic.data
    readonly property bool installed: (shown.installed ?? null) !== null
    readonly property var shots: shown.shots ?? []
    readonly property var paragraphs: shown.description ?? []
    readonly property var releases: shown.releases ?? []
    readonly property var facts: shown.info ?? []
    readonly property bool hasMain: shots.length > 0 || paragraphs.length > 0 || releases.length > 0
    readonly property real innerWidth: Math.min(Tokens.storePageWidth, width - 2 * Tokens.storeAppX)
    readonly property real innerX: (width - innerWidth) / 2
    readonly property bool sideBySide: hasMain && innerWidth >= Tokens.storeTwoColumnsFrom
    readonly property real mainWidth: sideBySide ? innerWidth - Tokens.storeSideColumn - 2 * Tokens.storeGap : innerWidth
    property bool shotsAsked: false

    onRestedChanged: if (rested) shotsAsked = true

    parts: header.parts
    scroller: box.flick

    Topic { id: appTopic; name: "store.app/" + appPage.appId }

    ScrollBox {
        id: box
        anchors.fill: parent

        AppHeader {
            id: header
            width: box.width
            appId: appPage.appId
            app: appPage.shown
            startIcon: appPage.startIcon
            startGlyph: appPage.startGlyph
            startName: appPage.startName
            innerX: appPage.innerX
            innerWidth: appPage.innerWidth
            roomAbove: appPage.backShown ? Tokens.storeAppTop : Tokens.storePaneTop
            landed: appPage.rested
            onInstallAsked: id => appPage.installAsked(id)
            onRemoveAsked: id => appPage.removeAsked(id)
        }

        Item {
            width: box.width
            implicitHeight: Math.max(main.y + main.implicitHeight, side.y + side.implicitHeight) + Tokens.storeAppBottom

            Column {
                id: main
                x: appPage.innerX
                y: Tokens.storeAppBodyTop
                width: appPage.mainWidth
                spacing: Tokens.storePartGap

                ReleaseNotes {
                    width: parent.width
                    visible: appPage.installed && appPage.releases.length > 0
                    releases: appPage.releases
                }
                ShotStrip {
                    width: parent.width
                    height: implicitHeight
                    shots: appPage.shots
                    colour: header.brand.colour
                    load: appPage.shotsAsked
                    onPicked: index => appPage.shotPicked(appPage.shown.name ?? "", appPage.shots, index)
                }
                AppAbout {
                    width: parent.width
                    paragraphs: appPage.paragraphs
                }
                ReleaseNotes {
                    width: parent.width
                    visible: !appPage.installed && appPage.releases.length > 0
                    releases: appPage.releases
                }
            }

            Column {
                id: side
                x: appPage.sideBySide ? appPage.innerX + appPage.innerWidth - width : appPage.innerX
                y: appPage.sideBySide || !appPage.hasMain ? main.y : main.y + main.implicitHeight + Tokens.storePartGap
                width: appPage.sideBySide ? Tokens.storeSideColumn : appPage.innerWidth
                spacing: Tokens.storePartGap

                VersionRows {
                    width: parent.width
                    variants: appPage.shown.variants ?? []
                    chosen: appPage.shown.package ?? ""
                    loading: appPage.shown.live === "loading"
                    onInstallAsked: id => appPage.installAsked(id)
                }
                Column {
                    width: parent.width
                    visible: appPage.facts.length > 0

                    Header {
                        first: true
                        inset: 0
                        below: Tokens.storeHeadingBelow
                        role: "headline"
                        text: "Information"
                    }
                    InfoRows {
                        width: parent.width
                        rows: appPage.facts
                        stacked: appPage.sideBySide
                    }
                }
            }
        }
    }

    Button {
        x: Tokens.storeBackX
        y: Tokens.pad
        visible: appPage.backShown
        filled: true
        ink: header.ink
        glyph: Tokens.glyphBack
        text: appPage.backText
        onClicked: appPage.backAsked()
    }
}
