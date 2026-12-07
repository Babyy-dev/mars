pragma ComponentBehavior: Bound
import QtQuick

EnrolStage {
    id: enrolView

    required property FingerprintPage owner
    readonly property var liveEnrol: owner.enrol
    property var enrol: null
    property bool ended: false
    readonly property bool canRetry: !!enrol?.failure?.retry
    readonly property bool swipes: owner.swipes
    readonly property bool stoppable: phase === "starting" || phase === "authorizing" || phase === "scanning" || (failed && canRetry)
    property bool saving: false
    property bool refused: false
    readonly property Pending gettingReady: Pending { active: enrolView.phase === "starting" }

    function follow(): void {
        if (!liveEnrol) {
            ended = enrol !== null
            return
        }
        const fresh = ended
        enrol = liveEnrol
        ended = false
        if (fresh)
            Qt.callLater(enrolView.settle)
    }
    function saveName(): void {
        if (saving || !enrol)
            return
        const typed = nameField.text.trim()
        saving = true
        refused = false
        owner.nameNew(enrol.slot, typed, typed !== "" ? typed : enrol.default_name ?? "")
    }
    function nameByDefault(): void {
        if (saving)
            return
        nameField.clear()
        saveName()
    }
    function leave(): void {
        if (phase === "naming")
            nameByDefault()
        else if (stoppable || failed)
            owner.stopEnrol()
    }
    function focusName(): void {
        if (phase === "naming")
            nameField.focusField()
    }
    function atEdges(): bool {
        return phase === "scanning" && share >= Tokens.ringEdgeShare
    }
    function headingNow(): string {
        if (phase === "starting")
            return gettingReady.shown ? "Getting the reader ready" : ""
        if (phase === "authorizing")
            return "Enter your password"
        if (failed)
            return enrol?.failure?.title ?? ""
        if (phase === "naming")
            return "Fingerprint ready"
        if (atEdges())
            return "Adjust your grip"
        return swipes ? "Swipe your finger" : "Place your finger"
    }
    function messageNow(): string {
        if (phase === "starting")
            return ""
        if (phase === "authorizing")
            return "Adding a fingerprint needs your password."
        if (failed)
            return enrol?.failure?.detail ?? ""
        if (phase === "naming")
            return "Give it a name you’ll recognise."
        if (enrol?.hint)
            return enrol.hint
        if (atEdges())
            return swipes ? "Swipe a little to the left or right of centre" : "Now rest the edges of your fingertip"
        if (done === 0)
            return swipes ? "Swipe down the reader, from the crease to the tip" : "Rest your finger on the reader, then lift it"
        return swipes ? "Lift and swipe again, the same way" : "Lift your finger, then rest it on the reader again"
    }

    touches: enrol?.touches ?? 0
    done: enrol?.done ?? 0
    phase: enrol?.phase ?? ""
    reading: !!enrol?.reading
    heading: headingNow()
    message: messageNow()

    onLiveEnrolChanged: follow()
    Component.onCompleted: {
        follow()
        forceActiveFocus()
    }
    Keys.onEscapePressed: event => {
        event.accepted = true
        leave()
    }

    onPhaseChanged: {
        if (phase !== "naming")
            return
        nameField.clear()
        refused = false
        Qt.callLater(enrolView.focusName)
    }

    Connections {
        target: enrolView.owner
        function onNamed(slot: string, ok: bool): void {
            if (slot !== enrolView.enrol?.slot)
                return
            enrolView.saving = false
            enrolView.refused = !ok
        }
    }

    naming: [
        Field {
            id: nameField
            objectName: "fingerprint.enrol.name"
            width: parent ? parent.width : 0
            placeholder: enrolView.enrol?.default_name ?? ""
            maxLength: Tokens.fingerprintNameMost
            error: enrolView.refused
            onEdited: enrolView.refused = false
            onAccepted: enrolView.saveName()
        },
        Item { width: 1; height: Tokens.gap },
        NameSuggestions {
            names: enrolView.owner.fingerprint.suggestions ?? []
            onPicked: name => {
                nameField.setText(name)
                enrolView.refused = false
                nameField.focusField()
            }
        }
    ]

    Button {
        objectName: "fingerprint.enrol.cancel"
        visible: enrolView.stoppable
        filled: true
        text: "Cancel"
        onClicked: enrolView.owner.stopEnrol()
    }
    Button {
        objectName: "fingerprint.enrol.save"
        visible: enrolView.phase === "naming"
        kind: "primary"
        text: "Save"
        enabled: !enrolView.saving
        onClicked: enrolView.saveName()
    }
    Button {
        objectName: enrolView.canRetry ? "fingerprint.enrol.retry" : "fingerprint.enrol.done"
        visible: enrolView.failed
        kind: "primary"
        text: enrolView.canRetry ? "Try again" : "Done"
        enabled: !enrolView.owner.startingEnrol
        onClicked: enrolView.canRetry ? enrolView.owner.startEnrol() : enrolView.owner.stopEnrol()
    }
}
