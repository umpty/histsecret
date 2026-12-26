_histsecret_guard() {
  emulate -L zsh
  (( $+commands[histsecret] )) || return 0
  print -rn -- "${1%$'\n'}" | histsecret check --program zsh
  (( pipestatus[2] == 1 )) && return 2
  return 0
}
autoload -Uz add-zsh-hook && add-zsh-hook zshaddhistory _histsecret_guard
