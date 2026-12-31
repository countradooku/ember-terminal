# Source once at the end of .zshrc for OSC 133 prompt and output navigation.
[[ -o interactive && $TERM_PROGRAM == Ember ]] || return 0
_ember_precmd() {
  local code=$?
  printf '\033]133;D;%d\007\033]133;A\007' "$code"
}
_ember_preexec() { printf '\033]133;C\007' }
typeset -ga precmd_functions preexec_functions
if (( ! $precmd_functions[(I)_ember_precmd] )); then
  precmd_functions+=(_ember_precmd)
  preexec_functions+=(_ember_preexec)
fi
