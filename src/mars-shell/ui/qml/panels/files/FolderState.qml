pragma ComponentBehavior: Bound
import QtQuick

EmptyState {
    id: folderState

    required property FileBrowser browser
    readonly property bool due: text !== "" || browser.waiting

    text: browser.waiting ? "" : browser.emptyText
    tone: browser.emptyTone
    picture: browser.waiting ? (browser.loadingFraction >= 0 ? ring : spinner) : null

    Component {
        id: ring
        ProgressRing { progress: folderState.browser.loadingFraction }
    }
    Component {
        id: spinner
        Spinner { spinning: true }
    }
}
