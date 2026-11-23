pragma ComponentBehavior: Bound
import QtQuick

ActivityView {
    id: page

    live: visible

    Topic {
        id: activityTopic
        name: page.visible ? "activity" : ""
        onChanged: {
            if (activityTopic.ready)
                page.activity = activityTopic.data
        }
    }
}
