pragma ComponentBehavior: Bound
import QtQuick

Grid {
    id: grid

    required property int count
    readonly property int fitting: Math.max(1, Math.floor((width + spacing) / (Tokens.schemeCardWidth + spacing)))
    readonly property real cardWidth: (width - (columns - 1) * spacing) / columns

    function lastRowShare(across: int): real {
        const left = count % across
        return left === 0 ? 1 : left / across
    }

    columns: fitting > 1 && lastRowShare(fitting - 1) > lastRowShare(fitting) ? fitting - 1 : fitting
    spacing: Tokens.fieldGap
}
