# xlr8 shell integration for zsh, loaded through ZDOTDIR.
#
# xlr8 points ZDOTDIR at this directory and passes the user's in
# XLR8_USER_ZDOTDIR (their ZDOTDIR, or $HOME). Each file here loads the
# user's file of the same name with ZDOTDIR set back to theirs, so their
# startup files run unchanged and in the usual order; .zshrc then installs
# the xlr8 hooks. The last startup file (.zshrc, or .zlogin in a login
# shell) restores ZDOTDIR for good.

__xlr8_zdotdir=$ZDOTDIR
__xlr8_user_zdotdir=${XLR8_USER_ZDOTDIR:-$HOME}

ZDOTDIR=$__xlr8_user_zdotdir
if [[ -r $ZDOTDIR/.zshenv ]]; then
    source "$ZDOTDIR/.zshenv"
fi
# A user .zshenv may move ZDOTDIR (to ~/.config/zsh, say): follow it.
__xlr8_user_zdotdir=$ZDOTDIR
ZDOTDIR=$__xlr8_zdotdir
