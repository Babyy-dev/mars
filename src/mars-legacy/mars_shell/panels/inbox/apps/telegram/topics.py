"""TopicBar: a forum's topics, as a row of choices over its conversation (Thread.set_bar).
"All" shows every topic's messages as they come; a topic shows only its own (Thread.
set_topic), fetched by the daemon as it's chosen (ViewingTopic), and what's sent then goes
into it. Each says how many are unread in it."""

from mars_shell.shared.pills import PillRow

ALL = 0


class TopicBar(PillRow):
    def __init__(self, service, chat: dict, thread):
        super().__init__(self.choose_topic, "topic-bar")
        self.service, self.chat, self.thread = service, chat, thread
        self.set_choices([(ALL, "All", 0)])
        service.topics(chat["id"], self.show_topics, failed=lambda _why: None)

    def show_topics(self, topics: list) -> None:
        if self.thread.chat is None or self.thread.chat.get("id") != self.chat["id"]:
            return  # (another chat opened meanwhile)
        self.set_choices([(ALL, "All", 0), *topics])

    def choose_topic(self, topic: int) -> None:
        self.thread.set_topic(None if topic == ALL else topic)
        self.service.viewing_topic(self.chat["id"], topic)
