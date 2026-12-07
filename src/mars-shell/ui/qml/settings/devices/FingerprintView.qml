pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: stackPage

    required property FingerprintPage owner
    property var view: null
    readonly property bool enrolShown: view === "enrol"

    function touched(good: bool): void {
        (shown.item as FingerprintEnrol)?.touched(good)
    }

    Loader {
        id: shown
        width: stackPage.width
        active: stackPage.visible
        sourceComponent: stackPage.enrolShown ? enrolView : listView
    }

    Component {
        id: listView
        FingerprintList {
            owner: stackPage.owner
        }
    }
    Component {
        id: enrolView
        FingerprintEnrol {
            owner: stackPage.owner
        }
    }
}
