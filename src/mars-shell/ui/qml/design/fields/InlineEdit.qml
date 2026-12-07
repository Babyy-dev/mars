pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: edit

    property SettingsRow row: null
    property Item slot: row ? row.editSlot : null
    property real textAlign: 1
    property real textSize: Tokens.body
    property var commit: text => ""
    property bool mono: false
    property int maxLength: 0
    property bool staysOpen: false
    property string was: ""
    property bool editing: false
    property bool waiting: false
    property bool _leaving: false
    readonly property Field field: inlineField
    readonly property int unlimitedLength: 32767
    signal done()
    signal failed(string why)
    signal edited()

    function begin(text: string): void {
        if (editing || !slot)
            return
        was = text
        inlineField.text = text
        inlineField.error = false
        editing = true
        if (row)
            row.editing = true
        inlineField.input.cursorPosition = inlineField.input.length
        inlineField.focusField()
    }
    function setText(text: string): void {
        inlineField.setText(text)
    }
    function save(leaving: bool): void {
        if (!editing || waiting)
            return
        const text = inlineField.text
        if (text === was) {
            end()
            return
        }
        _leaving = leaving
        const answer = commit(text)
        if (answer === null) {
            waiting = true
            return
        }
        settle(answer)
    }
    function resolve(why: string): void {
        if (!waiting)
            return
        waiting = false
        settle(why)
    }
    function settle(why: var): void {
        if (why) {
            failed(why)
            if (_leaving)
                end()
            else
                inlineField.error = true
            return
        }
        if (staysOpen && !_leaving) {
            was = ""
            inlineField.clear()
            return
        }
        end()
    }
    function cancel(): void {
        if (editing) {
            waiting = false
            end()
        }
    }
    function end(): void {
        editing = false
        was = ""
        if (row)
            row.editing = false
        done()
    }

    onRowChanged: if (!row) cancel()

    property Field _field: Field {
        id: inlineField
        kind: "inline"
        parent: edit.editing ? edit.slot : null
        textAlign: edit.textAlign
        textSize: edit.textSize
        mono: edit.mono
        maxLength: edit.maxLength > 0 ? edit.maxLength : edit.unlimitedLength
        width: parent ? parent.width : 0
        anchors.verticalCenter: parent ? parent.verticalCenter : undefined
        onAccepted: edit.save(false)
        onEdited: {
            inlineField.error = false
            edit.edited()
        }
        onFocusedChanged: if (!focused && edit.editing) edit.save(true)
        onKeyPressed: event => {
            if (event.key === Qt.Key_Escape) {
                edit.cancel()
                event.accepted = true
            }
        }
    }
}
