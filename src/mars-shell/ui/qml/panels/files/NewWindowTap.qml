import QtQuick

TapHandler {
    id: tap

    required property FileBrowser browser
    required property string folder

    gesturePolicy: TapHandler.ReleaseWithinBounds
    acceptedButtons: Qt.MiddleButton
    enabled: folder !== ""
    onTapped: tap.browser.newWindowAsked(tap.folder)
}
