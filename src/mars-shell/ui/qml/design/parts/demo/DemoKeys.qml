pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: keys

    required property list<string> caps
    required property var down
    property string pressedText

    spacing: Tokens.gap

    Repeater {
        model: keys.caps.length
        DemoKey {
            required property int index
            readonly property bool last: index === keys.caps.length - 1
            text: last && keys.pressedText !== "" ? keys.pressedText : keys.caps[index]
            down: keys.down[index] === true
        }
    }
}
