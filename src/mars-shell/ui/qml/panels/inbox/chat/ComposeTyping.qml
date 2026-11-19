pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: typingTold

    required property ChatView chatView
    required property string typed
    property bool quiet: false
    property bool told: false
    property bool setting: false
    property var toldTo: ({})
    readonly property bool typing: typed.trim() !== "" && !quiet

    function tell(what: string): void {
        if (what !== "")
            toldTo = chatView.placeArgs({})
        Core.call("inbox.typing", Object.assign({ what: what }, toldTo), Core.logged("inbox: typing"))
    }
    function sent(): void { told = false }
    function quietly(set: var): var {
        setting = true
        const result = set()
        setting = false
        return result
    }

    onTypedChanged: {
        if (typing && !setting) {
            told = true
            tell("typing")
        } else if (told) {
            told = false
            tell("")
        }
    }
}
