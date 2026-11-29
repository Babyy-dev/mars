pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: script

    property string commit
    property list<var> files
    property bool loading: false
    property string problem

    spacing: Tokens.controlGap

    Row {
        visible: script.loading
        spacing: Tokens.controlGap
        Spinner {
            anchors.verticalCenter: parent.verticalCenter
            spinning: script.loading
        }
        Txt {
            anchors.verticalCenter: parent.verticalCenter
            role: "sub"
            text: "Getting the build script"
        }
    }
    Txt {
        width: script.width
        visible: script.problem !== ""
        role: "danger"
        wrapMode: Text.Wrap
        text: script.problem
    }
    InsetCard {
        width: script.width
        visible: script.files.length > 0

        ScrollBox {
            id: box
            width: parent.width
            maxHeight: Tokens.storeSheetScroll
            spacing: Tokens.gap

            Repeater {
                model: script.files
                delegate: Column {
                    id: file
                    required property var modelData
                    width: box.width - box.indicatorRoom
                    spacing: Tokens.controlGap

                    Txt {
                        width: file.width
                        role: "header"
                        elide: Text.ElideMiddle
                        text: file.modelData.name ?? ""
                    }
                    ReadText {
                        width: file.width
                        mono: true
                        size: Tokens.secondary
                        shown: file.modelData.text ?? ""
                    }
                }
            }
        }
    }
    Txt {
        width: script.width
        visible: script.commit !== "" && script.files.length > 0
        role: "caption"
        elide: Text.ElideMiddle
        text: `This is exactly what gets built: commit ${script.commit}`
    }
}
