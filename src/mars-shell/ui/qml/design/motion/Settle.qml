pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: settle

    property bool rises: true
    readonly property real drop: rises && !Tokens.reducedMotion ? 10 : 0
    readonly property real fadesFrom: rises ? 0.5 : 0
    default property alias content: holder.data

    implicitWidth: holder.childrenRect.width
    implicitHeight: holder.childrenRect.height

    function play(): void {
        lowered.jump(drop)
        lowered.target = 0
        alpha.jump(fadesFrom)
        alpha.target = 1
    }

    Spring { id: lowered; feel: Feels.glide; target: 0 }
    Spring { id: alpha; feel: Feels.fade; target: 1 }

    Item {
        id: holder
        width: settle.width
        height: settle.height
        opacity: alpha.value
        transform: Translate { y: lowered.value }
    }
}
