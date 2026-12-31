# Source once at the end of .bashrc. Bash 5.1+ supports array PROMPT_COMMAND.
[[ $- == *i* && $TERM_PROGRAM == Ember ]] || return 0
_ember_prompt() {
  local code=$?
  printf '\033]133;D;%d\007\033]133;A\007' "$code"
  return "$code"
}
if [[ " ${PROMPT_COMMAND[*]} " != *' _ember_prompt '* ]]; then
  PS0=$'\033]133;C\007'"${PS0-}"
  PROMPT_COMMAND=(_ember_prompt "${PROMPT_COMMAND[@]}")
fi
