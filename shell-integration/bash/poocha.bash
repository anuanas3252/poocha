# poocha shell integration for bash. Sourced with --rcfile.
# First run the user's own startup file.
if [[ -f ~/.bashrc ]]; then source ~/.bashrc; fi
[[ -n "$POOCHA_SHELL_INTEGRATION" ]] || return 0
[[ $- == *i* ]] || return 0

__poocha_osc7() { printf '\e]7;file://%s%s\e\\' "$HOSTNAME" "$PWD"; }
# Percent-encodes one line for the cmdline option of the C mark.
# LC_ALL=C makes the loop walk bytes, so multibyte characters encode
# as their UTF-8 bytes.
__poocha_urlencode() {
    local LC_ALL=C
    local line="$1" encoded="" char i
    for ((i = 0; i < ${#line}; i++)); do
        char="${line:i:1}"
        case "$char" in
            [a-zA-Z0-9._~-]) encoded+="$char" ;;
            *) printf -v char '%%%02X' "'$char"; encoded+="$char" ;;
        esac
    done
    printf '%s' "$encoded"
}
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
    # `history 1` is the command that is about to run. The cmdline
    # option carries it to the terminal (percent-encoded).
    local num line
    builtin read -r num line <<< "$(HISTTIMEFORMAT='' builtin history 1)"
    printf '\e]133;C;cmdline=%s\e\\' "$(__poocha_urlencode "$line")"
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
# The mark needs a terminator. Use BEL (\a): the ST form (\e\\) does
# not survive the PS1 escape decoding next to the closing \]. Without
# a terminator the terminal swallows the input echo as OSC content.
PS1="${PS1}\[\e]133;B\a\]"
