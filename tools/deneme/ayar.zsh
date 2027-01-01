HISTFILE="${HISTFILE:-$HOME/.zsh_history}"
HISTSIZE=50000
SAVEHIST=50000
setopt share_history hist_ignore_all_dups hist_ignore_space
alias ..='cd ..'
alias ...='cd ../..'
alias ll='ls -lh'
alias la='ls -lhA'
mkcd() { mkdir -p -- "$1" && cd -- "$1"; }
autoload -Uz up-line-or-beginning-search down-line-or-beginning-search
zle -N up-line-or-beginning-search
zle -N down-line-or-beginning-search
bindkey '^[[A' up-line-or-beginning-search
bindkey '^[OA' up-line-or-beginning-search
bindkey '^[[B' down-line-or-beginning-search
bindkey '^[OB' down-line-or-beginning-search
__nova_pick() {
  local file picked
  file=$(mktemp) || return
  command nova pick "$file" </dev/tty >/dev/tty && picked=$(<"$file")
  command rm -f -- "$file"
  LBUFFER+=$picked
  zle reset-prompt
}
zle -N __nova_pick
if [[ $(bindkey '^G') == *(send-break|undefined-key) ]]; then
  bindkey '^G' __nova_pick
  bindkey -M isearch '^G' send-break
fi
