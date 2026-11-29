pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: searchPage

    required property string query
    signal aimed(Item source, list<Item> parts, real corner, string id)
    signal picked(Item source, list<Item> parts, real corner, string id)
    signal installAsked(string id)
    signal removeAsked(string id)
    signal shotPicked(string name, var shots, int index)

    property int sentGen: 0
    property int takenGen: 0
    property bool answered: false
    property string answeredText: ""
    property var apps: []
    property var packages: []
    property string chosenId: ""
    property int cursor: 0
    readonly property var entries: apps.concat(packages)
    readonly property string paneId: entries.some(entry => entry.id === chosenId) ? chosenId : (entries[0]?.id ?? "")
    readonly property real resultsWidth: Math.max(Tokens.storeResultsLeast, width * Tokens.storeResultsShare)
    readonly property bool paneShown: width - resultsWidth >= Tokens.storePaneLeast
    readonly property real rowsWidth: results.width - 2 * Tokens.storeGap

    function ask(): void {
        sentGen += 1
        Core.send("store.query", { gen: sentGen, text: query })
    }
    function take(): void {
        const latest = resultsTopic.data
        if (latest.gen !== sentGen || latest.text !== query)
            return
        const fresh = latest.gen !== takenGen
        apps = latest.apps ?? []
        packages = latest.packages ?? []
        answeredText = latest.text
        answered = true
        takenGen = latest.gen
        if (!fresh)
            return
        cursor = 0
        results.toTop()
    }
    function choose(source: Item, parts: list<Item>, corner: real, id: string): void {
        if (!paneShown) {
            picked(source, parts, corner, id)
            return
        }
        pane.show(id, true)
        chosenId = id
    }
    function moveCursor(to: int): void {
        if (entries.length === 0)
            return
        cursor = Math.max(0, Math.min(entries.length - 1, to))
        results.reveal(cursor)
        const result = results.itemAt(cursor) as ResultRow
        result?.row.forceActiveFocus()
    }

    onQueryChanged: ask()
    onPaneIdChanged: pane.show(paneId, false)
    onActiveFocusChanged: if (activeFocus) moveCursor(cursor)
    Component.onCompleted: ask()

    Keys.onPressed: event => {
        const step = ListKeys.step(event)
        if (step === 0)
            return
        event.accepted = true
        searchPage.moveCursor(searchPage.cursor + step)
    }

    Topic {
        id: resultsTopic
        name: "store.results"
        onChanged: searchPage.take()
    }

    ScrollList {
        id: results
        width: searchPage.paneShown ? searchPage.resultsWidth : searchPage.width
        height: searchPage.height
        model: searchPage.entries.length
        header: Column {
            x: Tokens.storeGap
            width: searchPage.rowsWidth
            topPadding: Tokens.storePageTop
            bottomPadding: Tokens.gap

            Txt {
                x: Tokens.storeRowPad
                width: parent.width - 2 * Tokens.storeRowPad
                role: "headline"
                wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                maximumLineCount: 2
                elide: Text.ElideRight
                text: `Search results for “${searchPage.query}”`
            }
            Txt {
                width: parent.width
                visible: searchPage.answered && searchPage.entries.length === 0
                topPadding: Tokens.storeEmptyPad
                bottomPadding: Tokens.storeEmptyPad
                role: "empty"
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                text: `Nothing called “${searchPage.answeredText}”. Check the spelling, or try what the app does.`
            }
        }
        footer: Item { height: Tokens.storePageBottom }
        delegate: ResultRow {
            id: result
            x: Tokens.storeGap
            width: searchPage.rowsWidth
            entry: searchPage.entries[result.index]
            heading: result.index === searchPage.apps.length ? "Other packages" : ""
            selected: searchPage.paneShown && result.entry.id === searchPage.paneId
            onReached: searchPage.cursor = result.index
            onAimed: (source, parts, corner, id) => {
                if (!searchPage.paneShown)
                    searchPage.aimed(source, parts, corner, id)
            }
            onPicked: (source, parts, corner, id) => searchPage.choose(source, parts, corner, id)
            onInstallAsked: id => searchPage.installAsked(id)
        }
    }

    Hairline {
        vertical: true
        visible: searchPage.paneShown
        x: searchPage.resultsWidth
        height: searchPage.height
    }

    SearchPane {
        id: pane
        visible: searchPage.paneShown
        x: searchPage.resultsWidth + 1
        width: searchPage.width - x
        height: searchPage.height
        onInstallAsked: id => searchPage.installAsked(id)
        onRemoveAsked: id => searchPage.removeAsked(id)
        onShotPicked: (name, shots, index) => searchPage.shotPicked(name, shots, index)
    }
}
