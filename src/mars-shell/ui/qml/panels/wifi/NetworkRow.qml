pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: nr
    required property WifiCard panel
    required property var net
    readonly property string glyphLock: "\u{F033E}"
    objectName: "wifi.network." + net.name
    indent: false
    title: net.name
    lead: net.glyph ?? ""
    readonly property bool asking: !!nr.panel.ask && nr.panel.ask.network === net.id
    sub: asking ? "Asking for the password"
       : nr.panel.joining === net.id ? "Joining…"
       : net.error ? net.error
       : net.sub ?? ""
    subError: !asking && nr.panel.joining !== net.id && !!net.error
    pending: nr.panel.joining === net.id || !!net.joining
    tip: net.tooltip ?? ""
    clickable: true
    onClicked: nr.panel.join(net)
    extra: net.lock ? lockGlyph : null
    below: asking ? askBox : null
    onAskingChanged: if (asking) nr.panel.reveal(nr)
    Component {
        id: lockGlyph
        RowMark { text: nr.glyphLock }
    }
    Component {
        id: askBox
        Column {
            spacing: Tokens.controlGap
            Row {
                width: parent.width
                spacing: Tokens.fieldGap
                Field {
                    id: pw
                    objectName: "wifi.ask.password"
                    width: parent.width - joinButton.width - Tokens.fieldGap
                    password: true
                    placeholder: "Password"
                    onAccepted: nr.panel.answer()
                }
                Button {
                    id: joinButton
                    objectName: "wifi.ask.join"
                    kind: "primary"
                    text: "Join"
                    enabled: pw.text !== ""
                    onClicked: nr.panel.answer()
                }
            }
            Txt {
                width: parent.width
                visible: !!nr.panel.ask && !!nr.panel.ask.note
                role: "sub"
                wrapMode: Text.Wrap
                color: Theme.red
                text: nr.panel.ask ? (nr.panel.ask.note ?? "") : ""
            }
        }
    }
}
