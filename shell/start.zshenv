# Embedded Zsh startup wrapper. Only used for interactive shells.
typeset -g _hioke_wrapper=$ZDOTDIR
if [[ $HIOKE_DOTDIR_SET == 1 ]]; then
  export ZDOTDIR=$HIOKE_DOTDIR
else
  unset ZDOTDIR
fi
unset HIOKE_DOTDIR HIOKE_DOTDIR_SET
if [[ -r ${ZDOTDIR-$HOME}/.zshenv ]]; then
  source "${ZDOTDIR-$HOME}/.zshenv"
fi
if [[ -o interactive && -o rcs ]]; then
  typeset -g _hioke_original=${ZDOTDIR-} _hioke_had_dir=${+ZDOTDIR}
  typeset -g _hioke_hooks=$_hioke_wrapper
  export ZDOTDIR=$_hioke_wrapper
fi
unset _hioke_wrapper
