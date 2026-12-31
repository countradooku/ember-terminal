if [[ $_hioke_had_dir == 1 ]]; then
  export ZDOTDIR=$_hioke_original
else
  unset ZDOTDIR
fi
# The system's zshrc on macOS already derived this from the wrapper folder.
if [[ $HISTFILE == $_hioke_hooks/* ]]; then
  HISTFILE=${ZDOTDIR-$HOME}/${HISTFILE:t}
fi
unset _hioke_original _hioke_had_dir _hioke_hooks
if [[ -r ${ZDOTDIR-$HOME}/.zshrc ]]; then
  source "${ZDOTDIR-$HOME}/.zshrc"
fi
