"""Telegram's own parts of the Inbox: a forum's topics over its conversation (topics.py),
and the account's folders over its chat list (folders.py)."""

from .folders import FolderBar
from .topics import TopicBar


def list_bar(service, on_pick):
    """Over the chat list, in this account's view: its folders."""
    return FolderBar(service, on_pick)


def attach(thread, service, chat: dict) -> None:
    """What only Telegram puts into an open conversation (after Thread.open)."""
    if chat.get("kind") == "forum":
        service.viewing_topic(chat["id"], 0)  # (a topic chosen last time isn't any more)
        thread.set_bar(TopicBar(service, chat, thread))
