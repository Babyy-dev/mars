pragma ComponentBehavior: Bound
import QtQuick

Glass {
    id: showcase
    readonly property alias menuAnchor: menuAnchor
    readonly property alias popGlyph: popGlyph
    readonly property alias dots: dots
    readonly property alias grow: grow
    readonly property alias swipeCard: swipeCard
    readonly property alias qr: qr

    padded: true
    width: 360
    height: col.implicitHeight + 2 * Tokens.pad + 2

    Column {
        id: col
        width: parent.width
        spacing: 0

        Header { text: "Design system"; first: true; busy: true }
        Group {
            width: parent.width
            SettingsRow { title: "Wi-Fi"; sub: "Hetairoi · 5 GHz"; lead: Tokens.glyphWifi; leadClass: "badge on"; chevron: true; clickable: true }
            SettingsRow { title: "A long name that must never widen the card it sits in"; value: "12%"; valueNum: true; lead: Tokens.glyphBluetooth; indent: true }
            SettingsRow { title: "Chosen"; check: true; pending: true; indent: true; trail: Component { Spinner { spinning: true } } }
        }
        Divider {}
        PillRow {
            width: parent.width
            choices: [{ key: 0, name: "All", count: 0 }, { key: 1, name: "Work", count: 3 }, { key: 2, name: "Friends", count: 1200 }]
        }
        Divider {}
        Row {
            spacing: 14
            height: 40
            Spinner { spinning: true; anchors.verticalCenter: parent.verticalCenter }
            GlyphSpinner { spinning: true; frames: ["·", "✢", "✳", "✶", "✻", "✽"]; anchors.verticalCenter: parent.verticalCenter }
            Badge { glyph: Tokens.glyphMuted; tone: "on"; anchors.verticalCenter: parent.verticalCenter }
            Badge { glyph: "!"; tone: "danger"; small: true; anchors.verticalCenter: parent.verticalCenter }
            BarModule { id: popGlyph; glyph: Tokens.glyphWifi; anchors.verticalCenter: parent.verticalCenter }
            PillButton { text: "Join"; kind: "go"; large: true; anchors.verticalCenter: parent.verticalCenter }
            Item { id: menuAnchor; width: 1; height: 30 }
        }
        DotsLoader { id: dots; anchors.horizontalCenter: parent.horizontalCenter }
        Marquee {
            maxWidth: 300
            running: true
            text: "A song with a title far too long for its place in the bar · An Artist"
            font.pixelSize: Tokens.secondary
        }
        Grow {
            id: grow
            width: parent.width
            Column {
                width: parent.width
                Footer { text: "Grow: these lines fold away and come back on GLIDE." }
                Footer { text: "A second line, so the height changes by more than a little." }
            }
        }
        Swipe {
            id: swipeCard
            width: parent.width
            collapse: true
            function letGoDemo(): void { follow(160); letGo() }
            RoundedBox {
                width: parent.width
                height: 40
                Concentric.minimum: Tokens.control
                color: Theme.alpha(Theme.fg, Tokens.fill)
                Txt { anchors.centerIn: parent; text: "Swipe me away" }
            }
        }
        Elastic {
            id: elastic
            width: parent.width
            height: 90
            flickable: list
            ListView {
                id: list
                anchors.fill: parent
                boundsBehavior: Flickable.StopAtBounds
                model: 12
                delegate: Txt { required property int index; text: "Row " + (index + 1); height: 22 }
            }
        }
        RoundedBox {
            id: qr
            width: 48
            height: 48
            radius: Tokens.small
            color: Theme.fg
        }
    }
}

