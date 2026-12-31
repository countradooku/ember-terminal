if [[ $_ember_had_dir == 1 ]]; then
  export ZDOTDIR=$_ember_original
else
  unset ZDOTDIR
fi
unset _ember_original _ember_had_dir
if [[ -r ${ZDOTDIR-$HOME}/.zshrc ]]; then
  source "${ZDOTDIR-$HOME}/.zshrc"
fi
