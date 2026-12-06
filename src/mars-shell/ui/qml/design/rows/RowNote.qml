pragma ComponentBehavior: Bound
import QtQuick

Txt {
    property string tone
    role: "sub"
    wrapMode: Text.Wrap
    color: Tokens.tone(tone, Theme.alpha(Theme.fg, Tokens.secondaryAlpha))
}
