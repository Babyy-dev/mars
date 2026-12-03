pragma ComponentBehavior: Bound
import QtQuick

SettingsGroup {
    id: section

    required property var scheme
    required property list<string> recolourCollections
    required property list<string> colours
    required property var wallpaper
    required property InFlight pictureTry
    required property ScrollBox box
    required property var run
    signal chosen(var picture)

    readonly property list<string> schemeCollections: scheme ? (scheme.wallpapers ?? []) : []
    readonly property string schemeId: scheme ? scheme.id : ""
    property var favouriteOverrides: ({})
    property var favouredRows: ({})
    readonly property var savedFavouriteRows: (wallpaper.favourites ?? {})[schemeId] ?? []
    readonly property list<string> savedFavourites: savedFavouriteRows.map(favourite => favourite.url)
    readonly property list<string> favourites: favouriteOverrides[schemeId] ?? savedFavourites
    property string pickedTab
    readonly property string tab: (pickedTab === "fav" && favourites.length) || pickedTab === "mine" || pickedTab === "any" || (pickedTab === "made" && schemeCollections.length) ? pickedTab
        : favourites.length ? "fav" : schemeCollections.length ? "made" : "any"
    readonly property list<string> collections: tab === "made" ? schemeCollections : tab === "any" ? recolourCollections : []
    readonly property var tabs: (favourites.length ? [{ key: "fav", name: "Favourites" }] : [])
        .concat(schemeCollections.length ? [{ key: "made", name: scheme ? `Made for ${scheme.name}` : "Made for" }] : [])
        .concat([{ key: "any", name: "Recoloured" }, { key: "mine", name: "Yours" }])
    property int shownCount: Tokens.wallpaperPage
    property string editing
    readonly property bool coreConnected: Core.connected
    readonly property bool loading: collections.some(repo => catalogs.replyOf({ repo: repo }) === undefined && catalogs.failureOf({ repo: repo }) === "")
    readonly property var recolourWhen: wallpaper.recolours ?? ({})
    readonly property real defaultStrength: wallpaper.default_strength ?? Tokens.recolourStrength
    readonly property var pictures: tab === "fav" ? favourites.map(url => savedFavouriteRows.find(row => row.url === url) ?? favouredRows[url])
        : collections.reduce((all, repo) => all.concat(catalogs.replyOf({ repo: repo })?.pictures ?? []), [])
    readonly property string fetchError: collections.map(repo => catalogs.failureOf({ repo: repo })).filter(error => error !== "")[0] ?? ""

    function fetch(): void {
        for (const repo of collections)
            catalogs.ask({ repo: repo })
    }
    function nearEnd(): void {
        if (tab !== "mine" && shownCount < pictures.length)
            shownCount += Tokens.wallpaperPage
    }
    function recolours(picture: var): bool {
        return picture.made_for.includes(schemeId) ? recolourWhen.made_for_scheme === true : recolourWhen.other === true
    }
    function choose(picture: var): void {
        chosen({ url: picture.url })
    }
    function favour(picture: var, on: bool): void {
        const scheme = schemeId
        const list = favourites.filter(url => url !== picture.url).concat(on ? [picture.url] : [])
        if (on)
            favouredRows = Object.assign({}, favouredRows, { [picture.url]: picture })
        favouriteOverrides = Object.assign({}, favouriteOverrides, { [scheme]: list })
        run("wallpaper.favourite", { scheme: scheme, url: picture.url, on: on }, () => {
            if (section.favouriteOverrides[scheme] === list)
                section.favouriteOverrides = Object.assign({}, section.favouriteOverrides, { [scheme]: undefined })
        })
    }

    onSchemeChanged: if (pickedTab !== "mine") pickedTab = ""
    onTabChanged: shownCount = Tokens.wallpaperPage
    onCollectionsChanged: {
        shownCount = Tokens.wallpaperPage
        fetch()
    }
    Component.onCompleted: fetch()
    onCoreConnectedChanged: if (coreConnected) fetch()

    CoreReplies { id: catalogs; verb: "wallpaper.catalog" }

    Item {
        id: tabsRow
        width: section.width
        height: choice.height + Tokens.settingsCardPad
        Segmented {
            id: choice
            x: Tokens.settingsCardPad
            y: Tokens.settingsCardPad
            width: Math.min(implicitWidth, tabsRow.width - 2 * Tokens.settingsCardPad)
            choices: section.tabs
            chosen: section.tab
            onPicked: key => {
                section.pickedTab = key
                section.editing = ""
            }
        }
    }

    WallpaperGrid {
        id: grid
        x: Tokens.settingsCardPad
        width: section.width - 2 * Tokens.settingsCardPad
        visible: section.tab !== "mine" && section.pictures.length > 0
        pictures: section.pictures
        shownCount: section.shownCount
        colours: section.colours
        recolours: section.recolours
        favourites: section.favourites
        defaultStrength: section.defaultStrength
        current: section.wallpaper.origin ?? ""
        pictureTry: section.pictureTry
        box: section.box
        onPicked: picture => section.choose(picture)
        onFavourited: (picture, on) => section.favour(picture, on)
    }

    Column {
        width: section.width
        visible: section.tab !== "mine" && section.tab !== "fav" && section.pictures.length === 0
        topPadding: Tokens.settingsCardPad
        bottomPadding: Tokens.settingsCardPad
        spacing: Tokens.fieldGap
        Spinner {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: waiting.shown
            spinning: visible
            Pending { id: waiting; active: section.loading }
        }
        Txt {
            width: parent.width
            visible: !section.loading
            horizontalAlignment: Text.AlignHCenter
            role: section.fetchError !== "" ? "danger" : "strong"
            wrapMode: Text.Wrap
            text: section.fetchError !== "" ? section.fetchError
                : section.tab === "made" && section.scheme ? `Nothing made for ${section.scheme.name} yet` : "No pictures"
        }
        Button {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: !section.loading && section.tab === "made" && section.fetchError === ""
            kind: "primary"
            text: "Show recoloured"
            onClicked: section.pickedTab = "any"
        }
    }

    YoursBody {
        width: section.width
        run: section.run
        visible: section.tab === "mine"
        wallpaper: section.wallpaper
        colours: section.colours
        defaultStrength: section.defaultStrength
        schemeName: section.scheme ? section.scheme.name : ""
        editing: section.editing
        onOpened: path => section.editing = path
        onCancelled: section.editing = ""
        onUsed: (path, strength) => {
            section.editing = ""
            section.chosen({ path: path, strength: strength })
        }
    }
}
