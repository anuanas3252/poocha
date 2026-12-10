# poocha zsh wrapper. Runs instead of the user's .zshrc.
local real="${POOCHA_ZSH_ZDOTDIR:-$HOME}"
ZDOTDIR="$real"
[[ -f "$real/.zshrc" ]] && source "$real/.zshrc"
[[ -n "$POOCHA_SHELL_INTEGRATION" ]] && source "${POOCHA_RESOURCES_DIR}/shell-integration/zsh/poocha-integration.zsh"
