# Login shells read this between .zshenv and .zshrc.
if [[ $_hioke_had_dir == 1 ]]; then
  export ZDOTDIR=$_hioke_original
else
  unset ZDOTDIR
fi
if [[ -r ${ZDOTDIR-$HOME}/.zprofile ]]; then
  source "${ZDOTDIR-$HOME}/.zprofile"
fi
# Keep a ZDOTDIR chosen in the profile for the rest of startup.
_hioke_original=${ZDOTDIR-} _hioke_had_dir=${+ZDOTDIR}
export ZDOTDIR=$_hioke_hooks
