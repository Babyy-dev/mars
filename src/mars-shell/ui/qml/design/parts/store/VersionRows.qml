pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: versions

    required property var variants
    required property string chosen
    property bool loading: false
    signal installAsked(string id)

    visible: variants.length > 0

    Header {
        first: true
        inset: 0
        below: Tokens.storeHeadingBelow
        role: "headline"
        text: "Other versions"
        busy: versions.loading
    }

    RoundedBox {
        width: versions.width
        implicitHeight: rows.implicitHeight
        Concentric.minimum: Tokens.control
        color: Theme.alpha(Theme.fg, Tokens.fill)

        Column {
            id: rows
            width: parent.width

            Repeater {
                model: versions.variants

                Item {
                    id: variant

                    required property var modelData
                    required property int index
                    readonly property bool picked: modelData.package === versions.chosen
                    readonly property string note: picked ? "Install picks this one" : modelData.installed ? "Installed" : ""

                    width: rows.width
                    implicitHeight: Math.max(words.implicitHeight, trail.height) + 2 * Tokens.pad

                    Hairline {
                        visible: variant.index > 0
                        width: parent.width
                    }
                    Column {
                        id: words
                        x: Tokens.storeVersionX
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.max(0, trail.x - Tokens.gap - x)
                        Txt {
                            width: parent.width
                            role: "strong"
                            mono: true
                            elide: Text.ElideMiddle
                            text: variant.modelData.package
                        }
                        Txt {
                            width: parent.width
                            visible: text !== ""
                            role: "sub"
                            elide: Text.ElideRight
                            text: variant.modelData.label ?? ""
                        }
                    }
                    Item {
                        id: trail
                        x: variant.width - width - Tokens.storeVersionX
                        anchors.verticalCenter: parent.verticalCenter
                        width: variant.note !== "" ? note.implicitWidth : button.implicitWidth
                        height: variant.note !== "" ? note.implicitHeight : button.implicitHeight
                        Txt {
                            id: note
                            visible: variant.note !== ""
                            role: "caption"
                            text: variant.note
                        }
                        AppButton {
                            id: button
                            visible: variant.note === ""
                            row: ({ id: `pkg:${variant.modelData.package}`, state: "available", desktop: null })
                            onInstallAsked: id => versions.installAsked(id)
                        }
                    }
                }
            }
        }
    }
}
