pragma ComponentBehavior: Bound
import QtQuick

PickRow {
    id: entry

    required property var row
    required property int index

    objectName: "clipboard.row." + index
    glyphLead: true
    lead: row.kind === "color" ? { swatch: row.swatch ?? row.color } : { glyph: row.glyph }
    title: row.title
    sub: row.meta ?? ""
    below: RoundImage {
        natural: true
        radius: Tokens.small
        fillMode: Image.Stretch
        source: entry.row.thumb ? "file://" + entry.row.thumb : ""
    }
}
