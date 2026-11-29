pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: today

    signal aimed(Item source, list<Item> parts, real corner, string id)
    signal picked(Item source, list<Item> parts, real corner, string id)
    signal installAsked(string id)
    signal recentAsked()

    readonly property var shown: todayTopic.data
    readonly property bool filled: shown.day !== undefined && shown.day !== null
    readonly property real halfWidth: (sections.width - Tokens.storeGap) / 2

    Topic { id: todayTopic; name: "store.today" }

    ScrollBox {
        anchors.fill: parent

        Column {
            id: sections
            x: (parent.width - width) / 2
            width: Math.min(Tokens.storePageWidth, parent.width - 2 * Tokens.storePageX)
            topPadding: Tokens.storePageTop
            bottomPadding: Tokens.storePageBottom
            spacing: Tokens.storeSectionGap

            Column {
                width: parent.width
                spacing: Tokens.storeTitleBelow

                Column {
                    width: parent.width
                    Txt { role: "display"; text: "Today" }
                    Txt {
                        visible: (today.shown.date ?? "") !== ""
                        role: "sub"
                        text: visible ? Qt.formatDate(Date.fromLocaleDateString(Qt.locale(), today.shown.date, "yyyy-MM-dd"), "dddd d MMMM") : ""
                    }
                }

                EmptyState {
                    visible: todayTopic.ready && !today.filled
                    glyph: Tokens.glyphApps
                    text: "Today's apps show once the catalog has downloaded"
                }

                Repeater {
                    model: today.filled ? [today.shown.day] : []
                    AppCard {
                        required property var modelData
                        width: sections.width
                        wide: true
                        kicker: "App of the Day"
                        card: modelData
                        onAimed: (source, parts, corner, id) => today.aimed(source, parts, corner, id)
                        onPicked: (source, parts, corner, id) => today.picked(source, parts, corner, id)
                        onInstallAsked: id => today.installAsked(id)
                    }
                }
            }

            Row {
                spacing: Tokens.storeGap
                Repeater {
                    model: today.shown.week ?? []
                    AppCard {
                        required property var modelData
                        width: today.halfWidth
                        kicker: "App of the Week"
                        card: modelData
                        onAimed: (source, parts, corner, id) => today.aimed(source, parts, corner, id)
                        onPicked: (source, parts, corner, id) => today.picked(source, parts, corner, id)
                        onInstallAsked: id => today.installAsked(id)
                    }
                }
            }

            Grid {
                columns: 2
                spacing: Tokens.storeGap
                Repeater {
                    model: today.shown.lists ?? []
                    ListCard {
                        required property var modelData
                        width: today.halfWidth
                        title: modelData.title
                        rows: modelData.rows
                        onAimed: (source, parts, corner, id) => today.aimed(source, parts, corner, id)
                        onPicked: (source, parts, corner, id) => today.picked(source, parts, corner, id)
                        onInstallAsked: id => today.installAsked(id)
                    }
                }
            }

            Column {
                width: parent.width
                visible: (today.shown.recent ?? []).length > 0

                Header {
                    first: true
                    inset: 0
                    below: Tokens.storeHeadingBelow
                    role: "headline"
                    text: "Recently updated"
                    trail: Component {
                        Button {
                            text: "See all"
                            onClicked: today.recentAsked()
                        }
                    }
                }
                Grid {
                    columns: 2
                    columnSpacing: Tokens.storeGap
                    Repeater {
                        model: today.shown.recent ?? []
                        AppRow {
                            required property var modelData
                            width: today.halfWidth
                            row: modelData
                            onAimed: (source, parts, corner, id) => today.aimed(source, parts, corner, id)
                            onPicked: (source, parts, corner, id) => today.picked(source, parts, corner, id)
                            onInstallAsked: id => today.installAsked(id)
                        }
                    }
                }
            }
        }
    }
}
