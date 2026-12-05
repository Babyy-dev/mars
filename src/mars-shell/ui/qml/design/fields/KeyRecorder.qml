pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: recorder

    property bool recording: false
    property string placeholder: "Type a shortcut"
    property list<string> caps
    property bool modifiersOnly: false
    property int heldModifiers: 0
    property Item focusBefore: null
    readonly property int allModifiers: Qt.MetaModifier | Qt.ControlModifier | Qt.AltModifier | Qt.ShiftModifier
    readonly property var modifierCaps: ({ SUPER: "Super", CTRL: "Ctrl", ALT: "Alt", SHIFT: "Shift" })
    readonly property list<int> lockAndLevelKeys: [Qt.Key_AltGr, Qt.Key_Mode_switch, Qt.Key_Hyper_L, Qt.Key_Hyper_R,
        Qt.Key_CapsLock, Qt.Key_NumLock, Qt.Key_ScrollLock, Qt.Key_Kana_Lock, Qt.Key_Kana_Shift,
        Qt.Key_Eisu_Shift, Qt.Key_Eisu_toggle]
    readonly property list<string> heldCaps: namesOf(heldModifiers).map(name => modifierCaps[name])
    readonly property bool showsPlaceholder: recording && heldModifiers === 0
    readonly property var shownCombos: recording ? (heldModifiers === 0 ? [] : [heldCaps])
                                                 : (caps.length === 0 ? [] : [caps])
    readonly property bool windowActive: Window.active
    readonly property int edge: 1
    readonly property real pad: recording ? Tokens.fieldPad + edge : 0

    signal pressed(var modifiers, int keycode)
    signal cancelled()

    function namesOf(modifiers: int): list<string> {
        const names = []
        if (modifiers & Qt.MetaModifier)
            names.push("SUPER")
        if (modifiers & Qt.ControlModifier)
            names.push("CTRL")
        if (modifiers & Qt.AltModifier)
            names.push("ALT")
        if (modifiers & Qt.ShiftModifier)
            names.push("SHIFT")
        return names
    }
    function modifierOf(key: int): int {
        switch (key) {
        case Qt.Key_Meta:
        case Qt.Key_Super_L:
        case Qt.Key_Super_R:
            return Qt.MetaModifier
        case Qt.Key_Control:
            return Qt.ControlModifier
        case Qt.Key_Alt:
            return Qt.AltModifier
        case Qt.Key_Shift:
            return Qt.ShiftModifier
        }
        return 0
    }
    function cancelOnLoss(listening: bool): void {
        if (recording && !listening)
            cancelled()
    }
    function startOrStop(): void {
        heldModifiers = 0
        if (recording) {
            focusBefore = Window.activeFocusItem
            forceActiveFocus()
            return
        }
        const back = focusBefore
        focusBefore = null
        if (back && (activeFocus || !windowActive))
            back.forceActiveFocus()
    }
    function took(event: KeyEvent): void {
        const own = modifierOf(event.key)
        if (own !== 0) {
            heldModifiers = (event.modifiers | own) & allModifiers
            return
        }
        if (event.isAutoRepeat || lockAndLevelKeys.includes(event.key))
            return
        const held = event.modifiers & allModifiers
        if (event.key === Qt.Key_Escape && held === 0) {
            cancelled()
            return
        }
        pressed(namesOf(held), modifiersOnly ? 0 : event.nativeScanCode)
    }

    implicitWidth: (showsPlaceholder ? hint.implicitWidth : combos.implicitWidth) + 2 * pad
    implicitHeight: Tokens.fieldHeight
    Accessible.role: Accessible.EditableText
    Accessible.name: shownCombos.length > 0 ? shownCombos[0].join(" ") : placeholder

    Component.onCompleted: {
        if (recording)
            startOrStop()
    }
    onRecordingChanged: startOrStop()
    onActiveFocusChanged: cancelOnLoss(activeFocus)
    onWindowActiveChanged: cancelOnLoss(windowActive)
    onVisibleChanged: cancelOnLoss(visible)

    Keys.onShortcutOverride: event => event.accepted = recorder.recording
    Keys.onPressed: event => {
        if (!recorder.recording)
            return
        event.accepted = true
        recorder.took(event)
    }
    Keys.onReleased: event => {
        if (!recorder.recording)
            return
        event.accepted = true
        recorder.heldModifiers = event.modifiers & ~recorder.modifierOf(event.key) & recorder.allModifiers
    }

    KeyGrab {
        active: recorder.recording && recorder.activeFocus
    }

    RoundedBox {
        anchors.fill: parent
        radius: Tokens.control
        color: Theme.alpha(Theme.fg, recorder.recording ? Tokens.fillFocus : 0)
        border.width: recorder.edge
        border.color: Theme.alpha(Theme.accent, recorder.recording ? Tokens.focusAlpha : 0)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
        Behavior on border.color { ColorAnimation { duration: Tokens.stateMs } }
    }

    Txt {
        id: hint
        x: recorder.pad
        anchors.verticalCenter: parent.verticalCenter
        visible: recorder.showsPlaceholder
        text: recorder.placeholder
        color: Theme.alpha(Theme.fg, Tokens.placeholderAlpha)
    }

    KeyCombos {
        id: combos
        x: recorder.pad
        anchors.verticalCenter: parent.verticalCenter
        visible: !recorder.showsPlaceholder
        combos: recorder.shownCombos
    }
}
