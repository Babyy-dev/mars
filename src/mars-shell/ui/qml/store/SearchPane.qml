pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: pane

    property bool firstInFront: true
    readonly property string shownId: firstInFront ? first.appId : second.appId
    signal installAsked(string id)
    signal removeAsked(string id)
    signal shotPicked(string name, var shots, int index)

    component PaneSlot: Fade {
        id: slot
        required property bool shown
        property string appId
        signal installAsked(string id)
        signal removeAsked(string id)
        signal shotPicked(string name, var shots, int index)
        anchors.fill: parent
        Loader {
            anchors.fill: parent
            active: slot.shown && (slot.current || slot.visible) && slot.appId !== ""
            sourceComponent: AppPage {
                appId: slot.appId
                backShown: false
                rested: true
                onInstallAsked: id => slot.installAsked(id)
                onRemoveAsked: id => slot.removeAsked(id)
                onShotPicked: (name, shots, index) => slot.shotPicked(name, shots, index)
            }
        }
    }

    function show(id: string, crossfade: bool): void {
        if (id === shownId)
            return
        const front = firstInFront ? first : second
        const back = firstInFront ? second : first
        if (!crossfade) {
            front.appId = id
            return
        }
        back.appId = id
        firstInFront = !firstInFront
    }

    PaneSlot {
        id: first
        current: pane.firstInFront
        shown: pane.visible
        onInstallAsked: id => pane.installAsked(id)
        onRemoveAsked: id => pane.removeAsked(id)
        onShotPicked: (name, shots, index) => pane.shotPicked(name, shots, index)
    }
    PaneSlot {
        id: second
        current: !pane.firstInFront
        shown: pane.visible
        onInstallAsked: id => pane.installAsked(id)
        onRemoveAsked: id => pane.removeAsked(id)
        onShotPicked: (name, shots, index) => pane.shotPicked(name, shots, index)
    }
}
