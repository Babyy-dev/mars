pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    property bool qrShown: false

    title: qrShown ? "Hide QR Code" : "Show QR Code"
    titleColor: Theme.accent
    clickable: true
}
