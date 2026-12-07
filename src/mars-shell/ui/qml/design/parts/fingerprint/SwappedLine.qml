pragma ComponentBehavior: Bound
import QtQuick

Txt {
    id: line

    property string words

    text: words
    opacity: alpha.value
    onWordsChanged: {
        alpha.jump(0)
        alpha.target = 1
    }

    Spring { id: alpha; feel: Feels.fade; target: 1 }
}
