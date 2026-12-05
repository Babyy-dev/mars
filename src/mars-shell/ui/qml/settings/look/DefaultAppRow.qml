pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property string current
    required property var apps
    required property var act

    readonly property var shownApp: apps.find(app => app.id === appPick.shown) ?? null

    lead: Tokens.glyphApps
    iconNames: shownApp && shownApp.icon ? [shownApp.icon] : null
    value: shownApp ? "" : "Not set"
    enabled: apps.length > 0
    busy: appPick.holding
    pickOptions: apps.map(app => [app.name, app.id, "", app.icon ? [app.icon] : null])
    pickChosen: appPick.shown
    onPickMade: id => appPick.choose(id, row.act)

    HeldPick { id: appPick; inEffect: row.current }
}
