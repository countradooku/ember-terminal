# Source once at the end of .zshrc for OSC 133 prompt and output navigation.
[[ -o interactive && $TERM_PROGRAM == Hioke ]] || return 0
_hioke_precmd() {
  local code=$?
  printf '\033]133;D;%d\007\033]133;A\007' "$code"
}
_hioke_preexec() { printf '\033]133;C\007' }
typeset -ga precmd_functions preexec_functions
if (( ! $precmd_functions[(I)_hioke_precmd] )); then
  precmd_functions+=(_hioke_precmd)
  preexec_functions+=(_hioke_preexec)
fi
