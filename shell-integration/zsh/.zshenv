# poocha ZDOTDIR entry point. zsh sources this file first.
# Source the user's real .zshenv. Do NOT change ZDOTDIR here:
# zsh must still read poocha's .zshrc from this directory next.
# No `local`: this file is sourced at the top level, not in a
# function.
__poocha_real="${POOCHA_ZSH_ZDOTDIR:-$HOME}"
[[ -f "$__poocha_real/.zshenv" ]] && source "$__poocha_real/.zshenv"
unset __poocha_real
