HISTSIZE=50000
HISTFILESIZE=100000
HISTCONTROL=ignoreboth:erasedups
shopt -s histappend
alias ..='cd ..'
alias ...='cd ../..'
alias ll='ls -lh'
alias la='ls -lhA'
mkcd() { mkdir -p -- "$1" && cd -- "$1"; }
if [[ $- == *i* ]]; then
  bind '"\e[A": history-search-backward'
  bind '"\eOA": history-search-backward'
  bind '"\e[B": history-search-forward'
  bind '"\eOB": history-search-forward'
  __nova_pick() {
    local file picked
    file=$(mktemp) || return
    command nova pick "$file" </dev/tty >/dev/tty && picked=$(<"$file")
    command rm -f -- "$file"
    READLINE_LINE=${READLINE_LINE:0:READLINE_POINT}$picked${READLINE_LINE:READLINE_POINT}
    READLINE_POINT=$((READLINE_POINT + ${#picked}))
  }
  if ((BASH_VERSINFO[0] >= 4)) && [[ $(bind -X) != *'"\C-g"'* ]]; then
    bind -x '"\C-g": __nova_pick'
  fi
fi
