pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: page

    property string title
    property string verb
    property var args: ({})
    property var rows: []
    property bool loading: false
    property string failed
    property string emptyText
    property real stateY: 0
    default property alias content: bodyBox.data
    property alias trailing: trailBox.data
    readonly property bool loads: verb !== ""
    readonly property bool vacant: loads && !loading && rows.length === 0
    readonly property bool waiting: loads && loading && rows.length === 0 && pending.shown
    readonly property real bodyY: heading.height + Tokens.pad
    property int asking: 0

    function load(): void {
        if (!loads)
            return
        asking += 1
        const mine = asking
        loading = true
        Core.call(verb, args, (ok, answer) => {
            if (mine !== page.asking)
                return
            Core.logged("inbox: " + page.verb.split(".").pop())(ok, answer)
            page.loading = false
            page.rows = ok ? answer.rows ?? [] : []
            page.failed = ok ? "" : answer.msg ?? ""
        })
    }

    Component.onCompleted: load()
    Pending { id: pending; active: page.loads && page.loading && page.rows.length === 0 }

    Item {
        id: heading
        width: page.width
        height: Math.max(titleText.implicitHeight, trailBox.childrenRect.height)
        Txt {
            id: titleText
            anchors.verticalCenter: parent.verticalCenter
            leftPadding: Tokens.messageGap
            role: "title"
            text: page.title
        }
        Item {
            id: trailBox
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            width: childrenRect.width
            height: childrenRect.height
        }
    }
    Item {
        id: bodyBox
        y: page.bodyY
        width: page.width
        height: page.height - y
    }
    Txt {
        visible: page.loads && page.failed !== "" && page.rows.length > 0
        y: page.bodyY + page.stateY
        width: page.width
        leftPadding: Tokens.messageGap
        role: "danger"
        wrapMode: Text.Wrap
        text: page.failed
    }
    EmptyState {
        visible: page.waiting || (page.vacant && (page.failed !== "" || page.emptyText !== ""))
        y: page.bodyY + page.stateY
        tone: page.failed !== "" && !page.loading ? "danger" : "empty"
        picture: page.waiting ? spinner : null
        text: page.waiting ? "" : page.failed !== "" ? page.failed : page.emptyText
    }
    Component {
        id: spinner
        Spinner { spinning: true }
    }
}
