fdict(1)

# NAME

fdict - a small floating dictionary for Wayland

# SYNOPSIS

*fdict* [_options_] [_word_]

# DESCRIPTION

Opens a dictionary window, ready to type into. Running it again closes it, or
brings it to you if another window has the keyboard, so one key can do it all.
With _word_, opens at that word, or shows it in the window that is already open.

Tiling compositors float the window at first. It can be resized and tiled like
any other.

# OPTIONS

*-p*, *--print*
	Print the entry for _word_ in the terminal.

*--raw*
	Print the entry for _word_ as it is stored.

*--dict* _file_
	Read _file_ instead of the installed dictionary.

# KEYS

*Up*, *Down*
	Choose a match.

*Tab*, *Shift+Tab*, *Enter*
	Move between links and follow one. With no link chosen, *Enter* takes the
	word on show as the query.

*Alt+Left*, *Alt+Right*
	Back and forward.

*Ctrl+D*, *Ctrl+S*, *Ctrl+O*, *Ctrl+R*
	Jump to definitions, synonyms, origin or related words.

*Page Up*, *Page Down*, *Ctrl+Home*, *Ctrl+End*
	Scroll.

*Ctrl+A*, *Ctrl+W*, *Ctrl+U*
	Select the query, delete a word, clear it.

*Escape*
	Close.

# FILES

_~/.config/fdict/config_
	Settings, one _key = value_ per line.

_~/.local/share/fdict/en.fdict_
	The dictionary, made by *fdict-build*.

# ENVIRONMENT

*FDICT_TRACE*
	If set, report on standard error when each frame was drawn and how long it
	took.
