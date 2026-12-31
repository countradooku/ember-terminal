# Embedded Zsh startup wrapper. Only used for interactive shells.
typeset -g _ember_wrapper=$ZDOTDIR
if [[ $EMBER_DOTDIR_SET == 1 ]]; then
  export ZDOTDIR=$EMBER_DOTDIR
else
  unset ZDOTDIR
fi
unset EMBER_DOTDIR EMBER_DOTDIR_SET
if [[ -r ${ZDOTDIR-$HOME}/.zshenv ]]; then
  source "${ZDOTDIR-$HOME}/.zshenv"
fi
if [[ -o interactive && -o rcs ]]; then
  typeset -g _ember_original=${ZDOTDIR-} _ember_had_dir=${+ZDOTDIR}
  typeset -g _ember_hooks=$_ember_wrapper
  export ZDOTDIR=$_ember_wrapper
fi
unset _ember_wrapper
