pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: card

    property var rows: []

    width: Math.max(Tokens.messageInfoWidth, implicitWidth)
    padding: Tokens.menuPad

    Txt {
        visible: card.rows.length === 0
        role: "sub"
        text: "Not delivered yet"
    }
    Repeater {
        model: card.rows
        delegate: Column {
            id: section
            required property var modelData
            width: card.width - 2 * card.padding
            Txt {
                visible: (section.modelData.title ?? "") !== ""
                role: "header"
                topPadding: Tokens.gap
                bottomPadding: Tokens.messageRunGap
                text: section.modelData.title ?? ""
            }
            Repeater {
                model: section.modelData.rows ?? []
                delegate: Item {
                    id: line
                    required property var modelData
                    width: section.width
                    implicitHeight: name.implicitHeight + 2 * Tokens.messageRunGap
                    Txt {
                        id: name
                        y: Tokens.messageRunGap
                        width: line.width - when.width - Tokens.cardPad
                        text: line.modelData.name ?? ""
                        elide: Text.ElideRight
                    }
                    Txt {
                        id: when
                        anchors.right: parent.right
                        y: Tokens.messageRunGap
                        role: "caption"
                        num: true
                        color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                        text: line.modelData.when ?? "—"
                    }
                }
            }
        }
    }
}
