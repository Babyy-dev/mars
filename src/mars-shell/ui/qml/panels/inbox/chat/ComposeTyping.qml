pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: typingTold

    required property ChatView chatView
    required property string typed
    property bool quiet: false
    property bool told: false
    property var toldTo: ({})
    readonly property bool typing: typed.trim() !== "" && !quiet

    function tell(what: string): void {
        if (what !== "")
            toldTo = chatView.placeArgs({})
        Core.call("inbox.typing", Object.assign({ what: what }, toldTo), Core.logged("inbox: typing"))
    }
    function sent(): void { told = false }

    onTypedChanged: {
        if (typing) {
            told = true
            tell("typing")
        } else if (told) {
            told = false
            tell("")
        }
    }
}
