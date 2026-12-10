# poocha ZDOTDIR entry point. zsh sources this file first.
# Source the user's real .zshenv. Do NOT change ZDOTDIR here:
# zsh must still read poocha's .zshrc from this directory next.
local real="${POOCHA_ZSH_ZDOTDIR:-$HOME}"
[[ -f "$real/.zshenv" ]] && source "$real/.zshenv"
