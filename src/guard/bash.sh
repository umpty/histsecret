_histsecret_guard() {
  local result=$? IFS=$' \t\n' last new found number
  last=$(HISTTIMEFORMAT=$'\x1f' builtin history 1)
  if [[ -n ${_histsecret_last+set} && $last != "$_histsecret_last" ]] && command -v histsecret > /dev/null; then
    new=$(_histsecret_new "$last")
    found=$(builtin printf '%s\n' "$new" | command histsecret check --program bash --numbered --saved-in "${HISTFILE:-/dev/null}")
    # Without this, bash 3.2 writes the whole file again when it closes, after a
    # command was taken out, and what other shells added is gone.
    if [[ -n $found ]] && (( BASH_VERSINFO[0] < 4 )); then
      shopt -s histappend
    fi
    if [[ $found == *saved* ]]; then
      builtin history -a
      if builtin printf '%s\n' "$new" | command histsecret check --program bash --numbered --saved-in "$HISTFILE" --remove --quiet > /dev/null; (( $? < 2 )); then
        builtin history -c
        builtin history -r
      fi
    else
      for number in $found; do
        builtin history -d "$number"
      done
    fi
  fi
  _histsecret_seen
  return "$result"
}
_histsecret_seen() {
  local result=$?
  _histsecret_last=$(HISTTIMEFORMAT=$'\x1f' builtin history 1)
  return "$result"
}
_histsecret_new() {
  local before=${_histsecret_last%%[!0-9 ]*} now=${1%%[!0-9 ]*} list text
  if [[ -z $_histsecret_last ]]; then
    HISTTIMEFORMAT=$'\x1f' builtin history
    return
  fi
  local count=$(( ${now// } - ${before// } ))
  text=${_histsecret_last#"$before"}
  if (( count > 0 )); then
    list=$(HISTTIMEFORMAT=$'\x1f' builtin history "$(( count + 1 ))")
    if [[ $list == "$_histsecret_last"$'\n'* ]]; then
      builtin printf '%s' "${list#"$_histsecret_last"$'\n'}"
      return
    fi
  fi
  if [[ ${HISTCONTROL-} == *erasedups* ]]; then
    list=$(HISTTIMEFORMAT=$'\x1f' builtin history 100)
    if [[ $list == *"$text"$'\n'* ]]; then
      builtin printf '%s' "${list##*"$text"$'\n'}"
      return
    fi
  fi
  builtin printf '%s' "$1"
}
if [[ ${PROMPT_COMMAND[*]-} != *_histsecret_guard* ]]; then
  if (( BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] > 500 )); then
    PROMPT_COMMAND=(_histsecret_guard "${PROMPT_COMMAND[@]}" _histsecret_seen)
  else
    PROMPT_COMMAND="_histsecret_guard${PROMPT_COMMAND:+; $PROMPT_COMMAND}; _histsecret_seen"
  fi
fi
