if [[ $_ember_had_dir == 1 ]]; then
  export ZDOTDIR=$_ember_original
else
  unset ZDOTDIR
fi
# The system's zshrc on macOS already derived this from the wrapper folder.
if [[ $HISTFILE == $_ember_hooks/* ]]; then
  HISTFILE=${ZDOTDIR-$HOME}/${HISTFILE:t}
fi
unset _ember_original _ember_had_dir _ember_hooks
if [[ -r ${ZDOTDIR-$HOME}/.zshrc ]]; then
  source "${ZDOTDIR-$HOME}/.zshrc"
fi
