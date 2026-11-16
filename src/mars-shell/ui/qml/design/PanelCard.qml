pragma ComponentBehavior: Bound
import QtQuick

Glass {
    id: card
    property int cardWidth: Tokens.panelWidth
    readonly property real contentWidth: cardWidth - 2 * Tokens.pad - 2
    default property alias body: column.data

    padded: true
    width: cardWidth
    height: column.implicitHeight + 2 * Tokens.pad + 2

    Column {
        id: column
        width: card.contentWidth
    }
}
