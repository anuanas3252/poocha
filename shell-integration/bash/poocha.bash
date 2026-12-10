# poocha shell integration for bash. Sourced with --rcfile.
# First run the user's own startup file.
if [[ -f ~/.bashrc ]]; then source ~/.bashrc; fi
[[ -n "$POOCHA_SHELL_INTEGRATION" ]] || return 0
[[ $- == *i* ]] || return 0

__poocha_osc7() { printf '\e]7;file://%s%s\e\\' "$HOSTNAME" "$PWD"; }
__poocha_precmd() {
    local st=$?
    # PS0 runs in a subshell, so it cannot keep state. The D mark
    # uses the history instead: the number changes when a command ran.
    local num
    builtin read -r num _ <<< "$(HISTTIMEFORMAT='' builtin history 1)"
    if [[ -v __poocha_last_hist && "$num" != "$__poocha_last_hist" ]]; then
        printf '\e]133;D;%d\e\\' "$st"
    fi
    __poocha_last_hist=$num
    printf '\e]133;A;cl=line\e\\'
    __poocha_osc7
}
__poocha_preexec() {
    # Runs in a subshell (PS0 command substitution): output only.
    printf '\e]133;C\e\\'
}
# PS0 runs after the shell reads a command, before it runs it (bash 5+).
PS0='\[$(__poocha_preexec)\]'
# PROMPT_COMMAND runs before each prompt. Keep any existing entry.
if [[ $(builtin declare -p PROMPT_COMMAND 2>/dev/null) == "declare -a"* ]]; then
    PROMPT_COMMAND=("__poocha_precmd" "${PROMPT_COMMAND[@]}")
else
    case ";${PROMPT_COMMAND};" in
        *";__poocha_precmd;"*) ;;
        *) PROMPT_COMMAND="__poocha_precmd${PROMPT_COMMAND:+;$PROMPT_COMMAND}" ;;
    esac
fi
# The B mark goes at the end of the prompt: input starts after it.
PS1="${PS1}\[\e]133;B\]"
