pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: line

    required property string day
    required property bool startsDay
    required property string expression
    required property string result
    property bool arriving: false
    signal picked(bool withExpression)

    implicitHeight: arrive.implicitHeight
    height: implicitHeight

    Arrive {
        id: arrive
        width: line.width
        arrived: !line.arriving

        Column {
            width: line.width

            Txt {
                visible: line.startsDay
                width: parent.width
                leftPadding: Tokens.gap
                topPadding: Tokens.gap
                bottomPadding: Tokens.relatedGap
                role: "header"
                text: line.day
            }
            ListRow {
                id: row
                padX: Tokens.gap
                onClicked: line.picked((row.clickModifiers & Qt.ShiftModifier) !== 0)

                Column {
                    width: parent.width

                    Txt {
                        id: expressionText
                        width: parent.width
                        horizontalAlignment: Text.AlignRight
                        role: "sub"
                        elide: Text.ElideRight
                        maximumLineCount: 1
                        text: line.expression
                        TipHover { text: expressionText.truncated ? line.expression : "" }
                    }
                    Txt {
                        width: parent.width
                        horizontalAlignment: Text.AlignRight
                        role: "title"
                        num: true
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                        text: line.result
                    }
                }
            }
        }
    }
}
