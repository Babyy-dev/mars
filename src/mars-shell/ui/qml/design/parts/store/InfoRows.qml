pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: info

    required property var rows
    property bool stacked: false

    visible: rows.length > 0
    implicitHeight: lines.implicitHeight
    Concentric.minimum: Tokens.control
    color: Theme.alpha(Theme.fg, Tokens.fill)

    Column {
        id: lines
        width: info.width

        Repeater {
            model: info.rows

            Item {
                id: line

                required property var modelData
                required property int index
                readonly property string link: modelData.link ?? ""
                readonly property Item shown: link !== "" ? linked : plain
                readonly property real valueX: info.stacked ? Tokens.storeFactX : label.x + label.width + Tokens.storeGap
                readonly property real valueWidth: width - Tokens.storeFactX - valueX

                width: lines.width
                implicitHeight: 2 * Tokens.pad + (info.stacked ? label.implicitHeight + shown.height : Math.max(label.implicitHeight, shown.height))

                Hairline {
                    visible: line.index > 0
                    width: parent.width
                }
                Txt {
                    id: label
                    x: Tokens.storeFactX
                    y: Tokens.pad
                    role: "sub"
                    text: line.modelData.label
                }
                Txt {
                    id: plain
                    visible: line.link === ""
                    x: line.valueX
                    y: info.stacked ? label.y + label.height : Tokens.pad
                    width: line.valueWidth
                    horizontalAlignment: info.stacked ? Text.AlignLeft : Text.AlignRight
                    wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                    text: line.modelData.value
                }
                Button {
                    id: linked
                    visible: line.link !== ""
                    x: info.stacked ? line.valueX : line.valueX + line.valueWidth - width
                    y: info.stacked ? label.y + label.height : Tokens.pad
                    most: line.valueWidth
                    kind: "link"
                    text: line.modelData.value
                    tip: line.link
                    onClicked: Launch.call("spawn.open", { uri: line.link }, Core.logged("store: open a link"))
                }
            }
        }
    }
}
