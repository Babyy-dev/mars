pragma ComponentBehavior: Bound
import QtQuick

Glass {
    id: card
    property int cardWidth: Tokens.panelWidth
    property int padding: Tokens.pad
    readonly property real contentWidth: cardWidth - 2 * padding - 2
    default property alias body: column.data

    padded: true
    inset: padding
    width: cardWidth
    height: column.implicitHeight + 2 * padding + 2

    Column {
        id: column
        width: card.contentWidth
    }
}
