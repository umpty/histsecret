_histsecret_guard() {
  local result=$? entry
  entry=$(HISTTIMEFORMAT='' builtin history 1)
  if [[ -n ${_histsecret_last+set} && $entry != "$_histsecret_last" && $entry =~ ^[[:space:]]*([0-9]+)\*?[[:space:]]+(.*)$ ]] && command -v histsecret > /dev/null; then
    local number=${BASH_REMATCH[1]}
    if printf '%s' "${BASH_REMATCH[2]}" | histsecret check --program bash; (( PIPESTATUS[1] == 1 )); then
      builtin history -d "$number"
      entry=$(HISTTIMEFORMAT='' builtin history 1)
    fi
  fi
  _histsecret_last=$entry
  return "$result"
}
PROMPT_COMMAND="_histsecret_guard${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
