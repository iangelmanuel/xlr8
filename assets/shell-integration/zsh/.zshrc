# xlr8: the user's .zshrc with their ZDOTDIR (see .zshenv), then the xlr8
# hooks. Emits:
#
#   OSC 133;A / 133;B      prompt start / input start (inside PS1)
#   OSC 633;E;<cmd>;<nonce> command text (preexec $1), before C
#   OSC 133;C              command output starts (preexec)
#   OSC 133;D;<exit>       command finished (precmd)
#   OSC 7;file://host/path current directory, at every prompt
#
# To integrate by hand: copy the hook part below (after the user section)
# to the end of your .zshrc (without XLR8_NONCE no command text is sent).

ZDOTDIR=$__xlr8_user_zdotdir
if [[ -r $ZDOTDIR/.zshrc ]]; then
    source "$ZDOTDIR/.zshrc"
fi
__xlr8_user_zdotdir=$ZDOTDIR

# ZDOTDIR back to the user's for good (exported: nested zsh read theirs).
__xlr8_restore_zdotdir() {
    if [[ $__xlr8_user_zdotdir == "$HOME" ]]; then
        unset ZDOTDIR
    else
        export ZDOTDIR=$__xlr8_user_zdotdir
    fi
    unset XLR8_USER_ZDOTDIR
    unfunction __xlr8_restore_zdotdir
}

if [[ -o login ]]; then
    # .zlogin still has to be read from here.
    ZDOTDIR=$__xlr8_zdotdir
else
    __xlr8_restore_zdotdir
fi

if [[ -o interactive ]] && (( ! ${+__xlr8_loaded} )); then
    typeset -g __xlr8_loaded=1

    # The nonce and blocks flag move to unexported variables: child processes
    # do not see them.
    typeset -g __xlr8_nonce=${XLR8_NONCE-}
    unset XLR8_NONCE
    typeset -gi __xlr8_blocks=0
    if [[ ${XLR8_BLOCKS-} == 1 ]]; then
        __xlr8_blocks=1
    fi
    unset XLR8_BLOCKS
    typeset -gi __xlr8_running=0
    typeset -g __xlr8_pwd="" __xlr8_url=""
    typeset -g __xlr8_ps1_a=$'%{\e]133;A\a%}' __xlr8_ps1_b=$'%{\e]133;B\a%}'

    # VS Code escaping: `\` -> `\\`, `;` and bytes below 0x20 -> `\xHH`.
    # Sets REPLY.
    __xlr8_escape() {
        emulate -L zsh
        setopt nomultibyte
        local s=$1 out="" c
        local -i i
        for (( i = 1; i <= ${#s}; i++ )); do
            c=${s[i]}
            if [[ $c == '\' ]]; then
                out+='\\'
            elif [[ $c == ';' ]] || (( #c < 32 )); then
                printf -v c '\\x%02x' "'$c"
                out+=$c
            else
                out+=$c
            fi
        done
        REPLY=$out
    }

    # Percent-encodes a path for OSC 7. Sets REPLY.
    __xlr8_urlencode() {
        emulate -L zsh
        setopt nomultibyte
        local s=$1 out="" c
        local -i i
        for (( i = 1; i <= ${#s}; i++ )); do
            c=${s[i]}
            if [[ $c == [A-Za-z0-9/._~:-] ]]; then
                out+=$c
            else
                printf -v c '%%%02X' "'$c"
                out+=$c
            fi
        done
        REPLY=$out
    }

    __xlr8_preexec() {
        if [[ -n $__xlr8_nonce ]]; then
            __xlr8_escape "$1"
            printf '\e]633;E;%s;%s\a' "$REPLY" "$__xlr8_nonce"
        fi
        printf '\e]133;C\a'
        __xlr8_running=1
    }

    # First precmd hook: D for the command that ended, then OSC 7.
    __xlr8_precmd() {
        local -i ret=$?
        if (( __xlr8_running )); then
            printf '\e]133;D;%s\a' "$ret"
            __xlr8_running=0
        fi
        if [[ $PWD != "$__xlr8_pwd" ]]; then
            __xlr8_urlencode "$PWD"
            __xlr8_url="file://$HOST$REPLY"
            __xlr8_pwd=$PWD
        fi
        printf '\e]7;%s\a' "$__xlr8_url"
        return $ret
    }

    # Last precmd hook: wrap the prompt again if a theme rebuilt it
    # (or replace it with the minimal prompt in blocks mode).
    __xlr8_wrap_prompt() {
        if (( __xlr8_blocks )); then
            PS1="$__xlr8_ps1_a$__xlr8_ps1_b"
            RPROMPT=""
            RPS1=""
        elif [[ $PS1 != "$__xlr8_ps1_a"* ]]; then
            PS1="$__xlr8_ps1_a$PS1$__xlr8_ps1_b"
        fi
    }

    autoload -Uz add-zsh-hook
    add-zsh-hook preexec __xlr8_preexec
    # Ours first, so it reads the command's status before other hooks run.
    precmd_functions=(__xlr8_precmd ${precmd_functions:#__xlr8_precmd})
    add-zsh-hook precmd __xlr8_wrap_prompt
fi
