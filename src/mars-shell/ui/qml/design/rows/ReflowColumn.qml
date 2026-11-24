import QtQuick

Column {
    move: Transition {
        enabled: !Tokens.reducedMotion
        NumberAnimation { property: "y"; duration: Tokens.slideMs; easing.type: Easing.OutCubic }
        NumberAnimation { property: "opacity"; to: 1; duration: Tokens.slideMs; easing.type: Easing.OutCubic }
    }
    add: Transition {
        enabled: !Tokens.reducedMotion
        NumberAnimation { property: "opacity"; from: 0; to: 1; duration: Tokens.slideMs; easing.type: Easing.OutCubic }
    }
}
