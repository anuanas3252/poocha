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
# The C mark carries the command line (`$1` of preexec), percent-
# encoded for the cmdline option: `%` first, then `;` (the option
# parser splits on `;`), CR, LF, and ESC. The core decodes all `%XX`
# pairs, so the other bytes can stay as they are.
__poocha_preexec() {
    local cmd="$1"
    cmd="${cmd//'%'/%25}"
    cmd="${cmd//';'/%3B}"
    cmd="${cmd//$'\r'/%0D}"
    cmd="${cmd//$'\n'/%0A}"
    cmd="${cmd//$'\e'/%1B}"
    printf '\e]133;C;cmdline=%s\e\\' "$cmd"
    __poocha_cmd_running=1
}
autoload -Uz add-zsh-hook
add-zsh-hook precmd __poocha_precmd
add-zsh-hook preexec __poocha_preexec
# The B mark goes at the end of the prompt.
PS1="$PS1"$'%{\e]133;B\e\\%}'
