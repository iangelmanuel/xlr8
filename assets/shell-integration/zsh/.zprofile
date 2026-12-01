# xlr8: the user's .zprofile with their ZDOTDIR (see .zshenv).
ZDOTDIR=$__xlr8_user_zdotdir
if [[ -r $ZDOTDIR/.zprofile ]]; then
    source "$ZDOTDIR/.zprofile"
fi
__xlr8_user_zdotdir=$ZDOTDIR
ZDOTDIR=$__xlr8_zdotdir
