# bash completion for nova                                  -*- shell-script -*-
#
# Kurulum: bash-completion 2.x bu dosyayı
#   ~/.local/share/bash-completion/completions/nova  ya da
#   /usr/share/bash-completion/completions/nova
# yolundan kendiliğinden yükler. Üretmek için: nova completions bash

_nova() {
    local cur prev words cword
    if declare -F _init_completion >/dev/null 2>&1; then
        _init_completion || return
    else
        cur=${COMP_WORDS[COMP_CWORD]}
        prev=${COMP_WORDS[COMP_CWORD - 1]}
        words=("${COMP_WORDS[@]}")
        cword=$COMP_CWORD
    fi

    local commands="list launch store install check update pick export import completions man help --version --help"

    if ((cword == 1)); then
        COMPREPLY=($(compgen -W "$commands" -- "$cur"))
        return
    fi

    local i
    case ${words[1]} in
        list | ls)
            COMPREPLY=($(compgen -W "--all" -- "$cur"))
            ;;
        launch | run)
            # '--' sonrası araca aittir; Nova tamamlamaz.
            for ((i = 2; i < cword; i++)); do
                [[ ${words[i]} == -- ]] && return
            done
            if ((cword == 2)); then
                COMPREPLY=($(compgen -W "$(command nova list 2>/dev/null | cut -f1)" -- "$cur"))
            elif ((cword == 3)); then
                COMPREPLY=($(compgen -W "--" -- "$cur"))
            fi
            ;;
        store)
            ((cword == 2)) && COMPREPLY=($(compgen -W "search" -- "$cur"))
            ;;
        install)
            [[ $cur == -* ]] && COMPREPLY=($(compgen -W "--yes" -- "$cur"))
            ;;
        check | update | updates)
            COMPREPLY=($(compgen -W "--json" -- "$cur"))
            ;;
        pick)
            compopt -o default 2>/dev/null
            COMPREPLY=()
            ;;
        export)
            if [[ $cur == -* ]]; then
                COMPREPLY=($(compgen -W "--force" -- "$cur"))
            else
                compopt -o default 2>/dev/null
                COMPREPLY=()
            fi
            ;;
        import)
            if [[ $cur == -* ]]; then
                COMPREPLY=($(compgen -W "--dry-run" -- "$cur"))
            else
                compopt -o default 2>/dev/null
                COMPREPLY=()
            fi
            ;;
        completions)
            ((cword == 2)) && COMPREPLY=($(compgen -W "bash zsh fish" -- "$cur"))
            ;;
    esac
}

complete -F _nova nova
