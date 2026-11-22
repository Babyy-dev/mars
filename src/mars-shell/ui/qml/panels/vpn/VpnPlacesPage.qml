pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Vpn panel
    name: "places"
    title: "Server"

    property string query: ""
    property var opened: ({})
    readonly property var placeRows: places.list
    readonly property int placeCount: placeRows.filter(r => r.kind !== "city").length
    readonly property int providers: new Set(placeRows.map(r => r.provider)).size
    readonly property var placeGroups: groupPlaces(placeRows, query.trim().toLowerCase(), opened)

    function reset(): void {
        query = ""
        search.clear()
        opened = ({})
    }
    function clearQuery(): bool {
        if (query === "")
            return false
        query = ""
        search.clear()
        return true
    }
    function toggleCities(key: string): void {
        const next = Object.assign({}, opened)
        if (next[key])
            delete next[key]
        else
            next[key] = true
        opened = next
    }
    function countryEntries(country: var, cities: var, q: string, expandedByHand: bool): var {
        const matched = cities.filter(x => x.search.indexOf(q) >= 0)
        const hit = country.search.indexOf(q) >= 0
        if (q && !hit && !matched.length)
            return []
        const many = country.cities > 1
        const expanded = many && (expandedByHand || (q !== "" && matched.length > 0 && !hit))
        const entries = [{ row: country, many: many, expanded: expanded }]
        if (expanded)
            for (const city of (hit || !q ? cities : matched))
                entries.push({ row: city, many: false, expanded: false })
        return entries
    }
    function groupPlaces(all: var, q: string, byHand: var): var {
        const providerNames = [...new Set(all.map(r => r.provider))]
        const out = []
        for (const provider of providerNames) {
            const rows = all.filter(r => r.provider === provider)
            const found = []
            for (const r of rows) {
                if (r.kind === "country")
                    found.push(...countryEntries(r, rows.filter(x => x.kind === "city" && x.parent === r.id), q, !!byHand[r.id]))
                else if (r.kind === "server" && (!q || r.search.indexOf(q) >= 0))
                    found.push({ row: r, many: false, expanded: false })
            }
            if (found.length)
                out.push({ provider: provider, rows: found })
        }
        return out
    }

    Topic { id: places; name: page.panel.isOpen ? "vpn.places" : "" }

    Column {
        width: parent.width
        Field {
            id: search
            objectName: "vpn.search"
            visible: page.placeCount >= Tokens.placesSearchFrom
            width: parent.width
            kind: "search"
            placeholder: "Search"
            onEdited: text => page.query = text
            onCleared: page.query = ""
        }
        Gap { wide: false; visible: search.visible }
        ScrollBox {
            id: placeList
            width: parent.width
            height: Math.max(Tokens.subPageMinHeight, page.panel.mainHeight - Tokens.navHeight - (search.visible ? search.height + Tokens.pad : 0))
            maxHeight: height
            Repeater {
                model: page.placeGroups
                Column {
                    id: pg
                    required property var modelData
                    required property int index
                    width: placeList.width
                    Header {
                        visible: page.providers > 1
                        first: pg.index === 0
                        text: pg.modelData.provider
                    }
                    Gap { visible: page.providers <= 1 && pg.index > 0 }
                    Group {
                        width: parent.width
                        Repeater {
                            model: pg.modelData.rows
                            SettingsRow {
                                id: place
                                required property var modelData
                                readonly property var r: modelData.row
                                objectName: "vpn.place." + r.id
                                indent: true
                                size: r.kind === "city" ? "short" : ""
                                title: r.title
                                lead: r.kind === "city" ? " " : r.glyph
                                leadClass: r.kind === "country" ? "flag" : ""
                                check: r.id === (page.panel.busy !== null && page.panel.busy !== "" ? page.panel.busy : (page.panel.s.here ?? ""))
                                pending: r.id === page.panel.busy || !!r.pending
                                clickable: true
                                onClicked: page.panel.pick(r.id)
                                extra: Component {
                                    RowButton {
                                        shown: place.modelData.many
                                        glyph: Tokens.glyphNext
                                        tip: "Cities"
                                        turned: place.modelData.expanded
                                        onClicked: page.toggleCities(place.r.id)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            EmptyState {
                visible: page.placeGroups.length === 0
                text: page.placeRows.length === 0 ? "No servers yet. Add some under Manage Servers." : "No matches"
            }
        }
    }
}
