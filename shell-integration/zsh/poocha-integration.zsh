# poocha shell integration for zsh. Runs after the user's .zshrc.
[[ -n "$POOCHA_SHELL_INTEGRATION" ]] || return 0

__poocha_osc7() { printf '\e]7;file://%s%s\e\\' "$HOST" "$PWD"; }
__poocha_precmd() {
    local st=$?
    if [[ -n "$__poocha_cmd_running" ]]; then
        printf '\e]133;D;%d\e\\' "$st"
        __poocha_cmd_running=
    fi
    printf '\e]133;A;cl=line\e\\'
    __poocha_osc7
}
__poocha_preexec() { printf '\e]133;C\e\\'; __poocha_cmd_running=1; }
autoload -Uz add-zsh-hook
add-zsh-hook precmd __poocha_precmd
add-zsh-hook preexec __poocha_preexec
# The B mark goes at the end of the prompt.
PS1=$'%{\e]133;B\e\\%}'"$PS1"
