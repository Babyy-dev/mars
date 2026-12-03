pragma ComponentBehavior: Bound
import QtQuick

ActivityView {
    id: page

    readonly property bool seen: OnScreen.shown

    live: seen

    Topic {
        id: activityTopic
        name: page.seen ? "activity" : ""
        onChanged: {
            if (activityTopic.ready)
                page.activity = activityTopic.data
        }
    }
}
