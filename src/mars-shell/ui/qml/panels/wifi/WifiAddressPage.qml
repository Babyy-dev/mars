pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property WifiCard panel
    required property string verb
    property var saved: ({})
    property bool manual: false
    property bool filled: true
    property bool changed: false
    property bool touched: false
    property bool saving: false
    property string message: ""
    property int saves: 0
    default property alias manualRows: manualColumn.data
    readonly property bool savable: changed && filled && !saving && !!panel.detailKnown
    signal drafted()
    signal entered()
    signal picked(bool wantsManual)
    signal saveAsked()

    onSavedChanged: if (!touched) draftFromSaved()

    function start(): void {
        ++saves
        saving = false
        message = ""
        draftFromSaved()
        entered()
    }
    function draftFromSaved(): void {
        touched = false
        manual = !!saved.manual
        drafted()
    }
    function edit(): void {
        touched = true
        message = ""
    }
    function pick(wantsManual: bool): void {
        edit()
        manual = wantsManual
        picked(wantsManual)
    }
    function save(): void {
        if (savable)
            saveAsked()
    }
    function send(manualArgs: var): void {
        const attempt = ++saves
        saving = true
        message = ""
        const args = Object.assign({ known: panel.detailKnown.id, manual: manual }, manual ? manualArgs : {})
        const shown = why => {
            if (attempt === page.saves)
                page.message = why
        }
        Core.call(verb, args, panel.replyShowing(`configure ${name}`, shown, ok => {
            if (attempt !== page.saves)
                return
            page.saving = false
            if (ok && page.pages.current === page.name)
                page.pages.stepBack()
        }))
    }

    ScrollBox {
        width: parent.width
        height: Math.max(Tokens.subPageMinHeight, page.panel.mainHeight - Tokens.navHeight)
        maxHeight: height
        Group {
            width: parent.width
            SettingsRow {
                objectName: `wifi.${page.name}.automatic`
                title: "Automatic"
                check: !page.manual
                clickable: true
                onClicked: page.pick(false)
            }
            SettingsRow {
                objectName: `wifi.${page.name}.manual`
                title: "Manual"
                check: page.manual
                clickable: true
                onClicked: page.pick(true)
            }
        }
        Grow {
            width: parent.width
            open: page.manual
            Column {
                id: manualColumn
                width: parent.width
            }
        }
        Gap {}
        Button {
            objectName: `wifi.${page.name}.save`
            width: parent.width
            kind: "primary"
            text: page.saving ? "Saving…" : "Save"
            enabled: page.savable
            onClicked: page.save()
        }
        Footer {
            visible: page.message !== ""
            tone: "danger"
            text: page.message
        }
    }
}
