# The Store reads pacman's files and runs pacman, without linking libalpm

The Store reads installed and available packages straight from pacman's database files, and
makes changes by running `pacman` through a small root helper with a fixed list of actions.
It does not link libalpm.

Pamac links libalpm and breaks whenever a pacman release changes libalpm's ABI. Pacman's
database format has stayed the same for years, and running `pacman` itself keeps every
safety check pacman has.
