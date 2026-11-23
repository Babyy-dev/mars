pragma ComponentBehavior: Bound
import QtQuick

ListRow {
    id: pick

    property var lead: ({})
    property string title
    property string sub
    property string caption
    property alias below: under.data
    property bool glyphLead: false

    readonly property int leadSize: glyphLead ? 21 : 28
    readonly property int textGap: glyphLead ? 11 : 12
    readonly property int belowGap: 6
    readonly property real textX: leadSize + textGap

    Item {
        id: head
        width: parent.width
        height: Math.max(pick.leadSize, texts.implicitHeight)

        Lead {
            anchors.verticalCenter: parent.verticalCenter
            lead: pick.lead
            size: pick.leadSize
        }
        Column {
            id: texts
            x: pick.textX
            width: (trail.visible ? trail.x - pick.textGap : parent.width) - x
            anchors.verticalCenter: parent.verticalCenter
            Txt {
                width: parent.width
                role: "title"
                text: pick.title
                elide: Text.ElideRight
                maximumLineCount: 1
            }
            Txt {
                width: parent.width
                visible: pick.sub !== ""
                role: "meta"
                text: pick.sub
                elide: Text.ElideRight
                maximumLineCount: 1
            }
        }
        Txt {
            id: trail
            visible: pick.caption !== ""
            x: parent.width - width
            anchors.verticalCenter: parent.verticalCenter
            role: "caption"
            num: true
            text: pick.caption
        }
    }

    Item {
        id: under
        x: pick.textX
        y: head.height + (childrenRect.height > 0 ? pick.belowGap : 0)
        width: parent.width - x
        height: childrenRect.height
    }
}
