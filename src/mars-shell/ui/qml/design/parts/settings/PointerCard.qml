pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: card

    required property string name
    required property string author
    required property var colours
    property var pictures: ({})
    property bool custom: false
    property bool chosen: false
    property string chosenColour
    property bool busy: false
    signal picked()
    signal colourPicked(string id)
    signal opened()
    signal lost()

    readonly property list<string> shapes: ["arrow", "hand", "text"]
    readonly property real picture: 30
    readonly property real padX: 10
    readonly property real padTop: 12
    readonly property real padBottom: 8
    readonly property real pictureGap: 10
    readonly property real nameGap: 8

    spacing: Tokens.fieldGap

    Nudge {
        id: face
        width: card.width
        height: card.padTop + card.picture + card.nameGap + nameLine.implicitHeight + byLine.height + card.padBottom
        pressed: tap.pressed
        activeFocusOnTab: true
        Keys.onPressed: event => {
            if (ListKeys.activates(event)) {
                event.accepted = true
                card.picked()
            }
        }

        CardFace {
            id: ground
            width: face.width
            height: face.height
            color: Theme.alpha(Theme.fg, Tokens.fill)
            chosen: card.chosen

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                y: card.padTop
                spacing: card.pictureGap
                Repeater {
                    model: card.shapes
                    Item {
                        id: slot
                        required property string modelData
                        width: card.picture
                        height: card.picture
                        Image {
                            id: image
                            anchors.fill: parent
                            source: card.pictures[slot.modelData] ? "file://" + card.pictures[slot.modelData] : ""
                            sourceSize.width: card.picture
                            sourceSize.height: card.picture
                            fillMode: Image.PreserveAspectFit
                            asynchronous: true
                            opacity: arrival.value
                            onStatusChanged: if (image.status === Image.Error) card.lost()
                        }
                        Spring {
                            id: arrival
                            feel: Feels.fade
                            target: image.status === Image.Ready ? 1 : 0
                        }
                    }
                }
            }
            Txt {
                id: nameLine
                x: card.padX
                y: card.padTop + card.picture + card.nameGap
                width: (waiting.shown ? spinner.x - Tokens.controlGap : parent.width - card.padX) - x
                role: "strong"
                elide: Text.ElideRight
                text: card.name
            }
            Spinner {
                id: spinner
                x: parent.width - width - card.padX
                y: nameLine.y + (nameLine.height - height) / 2
                visible: waiting.shown
                spinning: waiting.shown
            }
            Item {
                id: byLine
                x: card.padX
                y: nameLine.y + nameLine.height
                width: parent.width - card.padX - Tokens.controlGap
                height: Math.max(byText.implicitHeight, link.implicitHeight)
                Txt {
                    id: byText
                    width: link.x - Tokens.controlGap
                    height: parent.height
                    role: "sub"
                    elide: Text.ElideRight
                    text: `by ${card.author}`
                }
                Button {
                    id: link
                    x: parent.width - width
                    kind: "icon"
                    glyph: Tokens.glyphGitHub
                    tip: "Open on GitHub"
                    onClicked: card.opened()
                }
            }
        }
        FocusRing {
            visible: face.activeFocus && !card.chosen
            around: ground
            cornerRadius: ground.radius
        }

        Pending { id: waiting; active: card.busy }
        HoverHandler { parent: face.hits; cursorShape: Qt.PointingHandCursor }
        TapHandler { id: tap; parent: face.hits; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: card.picked() }
    }

    Flow {
        width: card.width
        spacing: Tokens.controlGap
        Repeater {
            model: card.colours
            Swatch {
                required property var modelData
                colour: modelData.dot[0]
                outline: modelData.dot[1]
                tip: modelData.name
                chosen: card.chosen && card.chosenColour === modelData.id
                onPicked: card.colourPicked(modelData.id)
            }
        }
        Swatch {
            visible: card.custom
            text: "Custom"
            chosen: card.chosen && card.chosenColour === "custom"
            onPicked: card.colourPicked("custom")
        }
    }
}
