# Source once at the end of .bashrc. Output markers need PS0 from Bash 4.4.
[[ $- == *i* && $TERM_PROGRAM == Hioke ]] || return 0
_hioke_prompt() {
  local code=$?
  printf '\033]133;D;%d\007\033]133;A\007' "$code"
  return "$code"
}
if [[ " ${PROMPT_COMMAND[*]} " != *' _hioke_prompt '* ]]; then
  PS0=$'\033]133;C\007'"${PS0-}"
  if (( BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] >= 501 )); then
    PROMPT_COMMAND=(_hioke_prompt "${PROMPT_COMMAND[@]}")
  else
    # Older versions, such as the one in macOS, run only the first element.
    PROMPT_COMMAND="_hioke_prompt ${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
  fi
fi
