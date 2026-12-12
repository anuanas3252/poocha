# poocha zsh wrapper. Runs instead of the user's .zshrc.
# No `local`: this file is sourced at the top level, not in a
# function.
# Restore the user's real ZDOTDIR. When there was no original
# ZDOTDIR, unset it: zsh then uses HOME (the Ghostty behavior).
if [[ -n "${POOCHA_ZSH_ZDOTDIR+X}" ]]; then
    ZDOTDIR="$POOCHA_ZSH_ZDOTDIR"
    unset POOCHA_ZSH_ZDOTDIR
else
    unset ZDOTDIR
fi
__poocha_real="${ZDOTDIR:-$HOME}"
[[ -f "$__poocha_real/.zshrc" ]] && source "$__poocha_real/.zshrc"
unset __poocha_real
[[ -n "$POOCHA_SHELL_INTEGRATION" ]] && source "${POOCHA_RESOURCES_DIR}/shell-integration/zsh/poocha-integration.zsh"
