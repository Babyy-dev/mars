pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: field

    property bool checking: false
    required property real dot
    required property string secret
    readonly property alias text: textInput.text
    readonly property alias input: textInput
    readonly property real gapShare: 1.08
    readonly property real step: dot * (1 + gapShare)
    readonly property real popFrom: 0.4
    readonly property real checkingAlpha: 0.5
    readonly property real shadeShare: 0.6
    readonly property real dropShare: 0.12

    signal entered(string secret)
    signal edited(string secret)

    function followSecret(): void {
        if (textInput.text !== secret)
            textInput.text = secret
    }
    function take(): void { textInput.forceActiveFocus() }
    function matchDots(): void {
        while (typed.count < textInput.length)
            typed.append({ place: typed.count })
        if (typed.count > textInput.length)
            typed.remove(textInput.length, typed.count - textInput.length)
    }

    onSecretChanged: followSecret()
    Component.onCompleted: followSecret()

    implicitWidth: dot
    implicitHeight: dot * 2

    ListModel { id: typed }

    Spring {
        id: middle
        feel: Feels.glide
        target: Math.max(0, (typed.count - 1) / 2)
    }

    TextInput {
        id: textInput
        anchors.fill: parent
        opacity: 0
        focus: true
        echoMode: TextInput.Password
        readOnly: field.checking
        onAccepted: if (text !== "") field.entered(text)
        onTextChanged: {
            field.matchDots()
            if (text !== field.secret)
                field.edited(text)
        }
    }

    Lift {
        anchors.centerIn: parent
        width: field.width
        height: field.dot
        sigma: field.dot * field.shadeShare
        drop: field.dot * field.dropShare

        Item {
            width: field.width
            height: field.dot

            Repeater {
                model: typed
                delegate: RoundedBox {
                    required property int index
                    x: field.width / 2 - field.dot / 2 + (index - middle.value) * field.step
                    width: field.dot
                    height: field.dot
                    radius: field.dot / 2
                    color: field.checking ? Theme.alpha("white", field.checkingAlpha) : "white"
                    scale: pop.value
                    Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
                    Spring {
                        id: pop
                        feel: Feels.pop
                        value: field.popFrom
                        target: 1
                    }
                }
            }
        }
    }
}
