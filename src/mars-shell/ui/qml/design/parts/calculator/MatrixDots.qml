pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: dots

    property int rows: 0
    property int columns: 0
    readonly property int shownRows: Math.min(rows, Tokens.calculatorMatrixDotsMost)
    readonly property int shownColumns: Math.min(columns, Tokens.calculatorMatrixDotsMost)

    implicitWidth: field.implicitWidth + 2 * (Tokens.calculatorBracketWidth + Tokens.calculatorMatrixDotGap)
    implicitHeight: field.implicitHeight

    MatrixBracket {
        height: dots.height
        tick: 0
    }

    Grid {
        id: field
        anchors.centerIn: parent
        columns: Math.max(1, dots.shownColumns)
        spacing: Tokens.calculatorMatrixDotGap

        Repeater {
            model: dots.shownRows * dots.shownColumns

            Rectangle {
                width: Tokens.calculatorMatrixDot
                height: Tokens.calculatorMatrixDot
                color: Theme.alpha(Theme.fg, Tokens.calculatorMatrixDotAlpha)
            }
        }
    }

    MatrixBracket {
        x: dots.width - width
        height: dots.height
        tick: 0
        closing: true
    }
}
