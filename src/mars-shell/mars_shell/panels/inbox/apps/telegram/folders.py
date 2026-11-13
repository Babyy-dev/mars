"""FolderBar: a Telegram account's folders (made in Telegram: "Work", "Family"), as a row of
choices over its chat list, in that account's view. "All" is every chat; a folder is what
its rules hold (the daemon works them out: ListFolder). Each says how many of its chats
wait to be read. Not shown for an account without folders."""

from mars_shell.shared.pills import PillRow

ALL = 0


class FolderBar(PillRow):
    def __init__(self, service, on_pick):
        """on_pick(folder): a folder was chosen (ALL for every chat)."""
        super().__init__(on_pick, "folder-bar")
        self.service = service
        self.set_visible(False)
        self.refresh()

    def refresh(self) -> None:
        """The folders and their counts as they are now."""
        self.service.folders(self.show_folders, failed=lambda _why: None)

    def show_folders(self, folders: list) -> None:
        self.set_visible(bool(folders))
        self.set_choices([(ALL, "All", 0), *folders] if folders else [])

    def chats(self, then, limit: int) -> bool:
        """The chosen folder's chats, to then(rows); False when it's All (the usual list)."""
        if not self.chosen:
            return False
        self.service.folder_chats(self.chosen, then, limit=limit)
        return True
