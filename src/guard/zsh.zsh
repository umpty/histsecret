_histsecret_guard() {
  emulate -L zsh
  (( $+commands[histsecret] )) || return 0
  builtin print -rn -- "${1%$'\n'}" | command histsecret check --program zsh
  (( pipestatus[2] != 1 ))
}
autoload -Uz add-zsh-hook && add-zsh-hook zshaddhistory _histsecret_guard
