pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

Item {
    id: column

    required property History history
    property bool leading: false

    HistoryList {
        x: column.leading ? 0 : Tokens.calculatorBlockGap
        width: column.width - Tokens.calculatorBlockGap
        height: column.height
        history: column.history
    }

    Hairline {
        vertical: true
        x: column.leading ? column.width - width : 0
        height: column.height
    }
}
