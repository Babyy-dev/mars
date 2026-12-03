pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: card

    property var reactors: []
    property var yours: []
    property string showing: ""
    signal takeBack(string emoji)

    readonly property var everyone: reactors.flatMap(([emoji, names]) => names.map(name => ({ emoji: emoji, name: name })))
    readonly property var listed: showing === "" ? everyone : everyone.filter(person => person.emoji === showing)
    readonly property int rowsInView: 6
    readonly property real rowRoom: Tokens.faceS + Tokens.rowPad

    width: Math.max(Tokens.messageInfoWidth, tabs.visible ? tabs.implicitWidth + 2 * padding : 0)
    padding: Tokens.menuPad
    spacing: Tokens.messageGap

    Segmented {
        id: tabs
        visible: card.reactors.length > 1
        choices: [{ key: "", name: `All ${card.everyone.length}` }]
            .concat(card.reactors.map(([emoji, names]) => ({ key: emoji, name: `${emoji} ${names.length}` })))
        chosen: card.showing
        onPicked: key => card.showing = key
    }
    ScrollBox {
        width: card.width - 2 * card.padding
        maxHeight: card.rowsInView * card.rowRoom
        Repeater {
            model: card.listed
            delegate: ListRow {
                id: person
                required property var modelData
                readonly property bool mine: modelData.name === "You" && card.yours.includes(modelData.emoji)
                enabled: mine
                padX: Tokens.menuPad
                onClicked: card.takeBack(person.modelData.emoji)
                Avatar {
                    id: face
                    size: Tokens.faceS
                    name: person.modelData.name
                }
                Column {
                    anchors.left: face.right
                    anchors.leftMargin: Tokens.pad
                    anchors.right: emoji.left
                    anchors.rightMargin: Tokens.pad
                    anchors.verticalCenter: face.verticalCenter
                    Txt {
                        width: parent.width
                        text: person.modelData.name
                        elide: Text.ElideRight
                    }
                    Txt {
                        visible: person.mine
                        role: "sub"
                        text: "Click to remove"
                    }
                }
                Txt {
                    id: emoji
                    anchors.right: parent.right
                    anchors.verticalCenter: face.verticalCenter
                    text: person.modelData.emoji
                }
            }
        }
    }
}
