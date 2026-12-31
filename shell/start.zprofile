# Login shells read this between .zshenv and .zshrc.
if [[ $_ember_had_dir == 1 ]]; then
  export ZDOTDIR=$_ember_original
else
  unset ZDOTDIR
fi
if [[ -r ${ZDOTDIR-$HOME}/.zprofile ]]; then
  source "${ZDOTDIR-$HOME}/.zprofile"
fi
# Keep a ZDOTDIR chosen in the profile for the rest of startup.
_ember_original=${ZDOTDIR-} _ember_had_dir=${+ZDOTDIR}
export ZDOTDIR=$_ember_hooks
